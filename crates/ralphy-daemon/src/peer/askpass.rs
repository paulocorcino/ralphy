//! Askpass (ADR-0067 §3, ADR-0110 D4): `ssh` asks for a secret through its
//! askpass program, which is the `ralphy` binary. Started with `RALPHY_ASKPASS`
//! set, it reads the answer from the process that started `ssh`, over a
//! loopback socket guarded by a one-time nonce. So the secret never appears in
//! an argv, an environment variable or a file. `OpenSSH_for_Windows_9.5p2`
//! started with no console honours `SSH_ASKPASS_REQUIRE=force` with no
//! `DISPLAY` (measured 2026-09-30).

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

mod registry;
#[cfg(test)]
mod tests;

pub use registry::{Registry, Rule};

/// Set on the `ssh` child: `<port>:<nonce>` of the socket that answers.
pub const ASKPASS_ENV: &str = "RALPHY_ASKPASS";

/// How long the child side of the socket waits for the other.
const SOCKET_WAIT: Duration = Duration::from_secs(10);

/// How long a connection has to send its request.
const REQUEST_WAIT: Duration = Duration::from_secs(2);

/// How long a flow's nonce answers.
const FLOW_TTL: Duration = Duration::from_secs(300);

/// The longest nonce and prompt the socket reads.
const MAX_REQUEST: u64 = 4096;

/// A loopback socket that answers askpass requests from a [`Registry`]. It
/// stops when dropped. Each connection is read on its own thread, so one that
/// sends nothing delays no other.
#[derive(Debug)]
pub struct Listener {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn start(registry: Arc<Registry>) -> Result<Listener> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .context("opening the loopback socket for askpass")?;
        listener
            .set_nonblocking(true)
            .context("setting the askpass socket to non-blocking")?;
        let port = listener
            .local_addr()
            .context("reading the askpass socket")?
            .port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("askpass".to_owned())
            .spawn(move || accept_until_stopped(&listener, &registry, &flag))
            .context("starting the askpass thread")?;
        Ok(Listener {
            port,
            stop,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The environment that makes `ssh` run this binary as its askpass
    /// program, pointed at this socket with `nonce`.
    pub fn environment(&self, nonce: &str) -> Result<Vec<(String, String)>> {
        let exe = std::env::current_exe().context("finding this ralphy binary")?;
        let mut env = vec![
            ("SSH_ASKPASS".to_owned(), exe.display().to_string()),
            ("SSH_ASKPASS_REQUIRE".to_owned(), "force".to_owned()),
            (ASKPASS_ENV.to_owned(), format!("{}:{nonce}", self.port)),
        ];
        // OpenSSH before 8.4 ignores SSH_ASKPASS_REQUIRE and uses askpass only
        // when DISPLAY is set.
        if std::env::var_os("DISPLAY").is_none() {
            env.push(("DISPLAY".to_owned(), ":0".to_owned()));
        }
        Ok(env)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                tracing::debug!("the askpass thread panicked");
            }
        }
    }
}

/// Run `run` with the environment that makes `ssh` ask this process for
/// `secret` as a password, and answer until `run` returns. Returns what `run`
/// returned and the first prompt that was not answered.
pub fn serve<T>(
    secret: &str,
    run: impl FnOnce(&[(String, String)]) -> Result<T>,
) -> Result<(T, Option<String>)> {
    let registry = Arc::new(Registry::default());
    let listener = Listener::start(Arc::clone(&registry))?;
    let nonce = registry.register(secret, Rule::password(), FLOW_TTL);
    let result = run(&listener.environment(&nonce)?);
    drop(listener);
    let unhandled = registry.unhandled(&nonce);
    registry.forget(&nonce);
    Ok((result?, unhandled))
}

/// Accept connections on the non-blocking `listener` until `stop` is set or
/// the socket fails.
fn accept_until_stopped(listener: &TcpListener, registry: &Arc<Registry>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let registry = Arc::clone(registry);
                std::thread::spawn(move || {
                    if let Err(e) = answer(stream, &registry) {
                        tracing::debug!(error = %format!("{e:#}"), "an askpass request failed");
                    }
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                tracing::debug!(error = %e, "the askpass socket stopped");
                return;
            }
        }
    }
}

/// One askpass request: `<nonce>\n<prompt>`. The secret is written back only
/// for a nonce and a prompt the registry accepts.
fn answer(mut stream: TcpStream, registry: &Registry) -> Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(REQUEST_WAIT))?;
    stream.set_write_timeout(Some(SOCKET_WAIT))?;
    let mut request = Vec::new();
    (&mut stream)
        .take(MAX_REQUEST)
        .read_to_end(&mut request)
        .context("reading the askpass request")?;
    let (given, prompt) = match request.iter().position(|b| *b == b'\n') {
        Some(at) => {
            let (given, rest) = request.split_at(at);
            (given, rest.get(1..).unwrap_or_default())
        }
        None => (request.as_slice(), &b""[..]),
    };
    let prompt = String::from_utf8_lossy(prompt);
    if let Some(secret) = registry.answer(given, prompt.trim()) {
        stream.write_all(secret.as_bytes())?;
    }
    stream.shutdown(Shutdown::Both)?;
    Ok(())
}

/// The askpass side, run when `ssh` starts this binary with `RALPHY_ASKPASS`:
/// ask the flow for the answer to `prompt` and write it to `out`. An error
/// means no answer, so `ssh` stops asking.
pub fn run_child(env: &str, prompt: &str, mut out: impl Write) -> Result<()> {
    let reply = request(env, prompt)?;
    out.write_all(reply.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

/// Ask the socket named by `env` for the answer to `prompt`.
pub fn request(env: &str, prompt: &str) -> Result<Zeroizing<String>> {
    let (port, nonce) = env
        .split_once(':')
        .with_context(|| format!("{ASKPASS_ENV} is not <port>:<nonce>"))?;
    let port: u16 = port
        .parse()
        .with_context(|| format!("{ASKPASS_ENV} has no port"))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, SOCKET_WAIT)
        .context("connecting to the flow that holds the secret")?;
    stream.set_read_timeout(Some(SOCKET_WAIT))?;
    stream.set_write_timeout(Some(SOCKET_WAIT))?;
    stream.write_all(format!("{nonce}\n{prompt}").as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut reply = Zeroizing::new(String::new());
    stream
        .read_to_string(&mut reply)
        .context("reading the answer")?;
    if reply.is_empty() {
        bail!("no answer for the prompt {prompt:?}");
    }
    Ok(reply)
}
