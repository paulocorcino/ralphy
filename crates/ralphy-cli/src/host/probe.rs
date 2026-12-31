//! The tunnel probe of `ralphy host add`: open the tunnel the daemon would open,
//! ask `/api/peer/hello` through it once, and close it. The descriptor is
//! written only for a tunnel that reached the right daemon.

use std::io::Read;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::Child;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context as _};
use ralphy_daemon::peer::askpass::{serve_peer_key, spawn_waited, KeyRefused};
use ralphy_daemon::peer::tunnel::{ssh_program, tunnel_argv, tunnel_command};
use ralphy_daemon::peer::{PeerDescriptor, TunnelSpec};
use ralphy_daemon::wording::DaemonFailure;
use ralphy_wording::FailureSet as _;

use super::ssh::open_peer_key;

/// The host's daemon serves only its setup. One older than the ADR-0102 amendment of
/// 2026-12-31 refuses a correct access token too; a newer one refuses only a wrong token.
#[derive(Debug, thiserror::Error)]
#[error(
    "the first setup of Ralphy on this host is not finished, and its daemon did not accept the \
     access token: update Ralphy on the host, or sign in to it with SSH and run \
     `ralphy daemon setup`, then try again"
)]
pub(crate) struct SetupPending;

/// How long `ssh` has to sign in and open its local end.
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(100);

/// The `daemon_id` that answers through a tunnel with `spec`, or why nothing
/// did. The tunnel uses a free local port of its own, so it never meets the
/// tunnel the daemon may already hold for this host.
pub(crate) fn probe(spec: &TunnelSpec, token: Option<&str>) -> anyhow::Result<String> {
    try_tunnel(spec, token, HELLO)
}

/// The version of the daemon that answers through a tunnel to the paired `host`.
pub(crate) fn version(host: &PeerDescriptor) -> Result<String, String> {
    let spec = host.tunnel.as_ref().ok_or("it has no tunnel")?;
    try_tunnel(spec, Some(&host.token), ABOUT).map_err(|e| format!("{e:#}"))
}

/// A route of the daemon, and the field of its answer that is read.
type Question = (&'static str, &'static str);
const HELLO: Question = ("/api/peer/hello", "daemon_id");
const ABOUT: Question = ("/api/about", "version");

fn try_tunnel(
    spec: &TunnelSpec,
    token: Option<&str>,
    question: Question,
) -> anyhow::Result<String> {
    let ssh = ssh_program().context("this computer has no ssh")?;
    let port = free_port()?;
    let mut spec = TunnelSpec {
        local_port: port,
        ..spec.clone()
    };
    let (answer, said) = if spec.uses_peer_key {
        let key = open_peer_key(&ralphy_daemon::auth::store_dir()?)?;
        spec.identity_file = Some(key.path.display().to_string());
        let argv = tunnel_argv(&ssh, &spec);
        let ((answer, said), asked) = serve_peer_key(&key, |env| {
            open_and_ask(&argv, env, (port, token), question)
        })?;
        let words = said.as_deref().unwrap_or_default();
        if let Some(why) = KeyRefused::find(&key.path, &asked, words) {
            return Err(why.into());
        }
        (answer, said)
    } else {
        open_and_ask(&tunnel_argv(&ssh, &spec), &[], (port, token), question)?
    };
    // The line `ssh` printed names the refusal; the local socket error that
    // came with it says only that the connection was closed.
    answer.map_err(|why| match said {
        Some(said) if !why.is::<SetupPending>() => anyhow!("ssh said: {said}"),
        _ => why,
    })
}

/// Run the tunnel `argv` with the askpass environment `env` for one question: the answer of
/// the daemon, and the last line `ssh` wrote.
fn open_and_ask(
    argv: &[String],
    env: &[(String, String)],
    at: (u16, Option<&str>),
    question: Question,
) -> anyhow::Result<(anyhow::Result<String>, Option<String>)> {
    let mut cmd = tunnel_command(argv)?;
    let (mut child, _session) = spawn_waited(&mut cmd, env).context("could not start ssh")?;
    let answer = ask_through(&mut child, at, question);
    Ok((answer, end(child)))
}

fn free_port() -> anyhow::Result<u16> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .context("no free local port")
}

/// Wait for the local end, then ask the daemon.
fn ask_through(
    child: &mut Child,
    (port, token): (u16, Option<&str>),
    (route, field): Question,
) -> anyhow::Result<String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let deadline = Instant::now() + OPEN_TIMEOUT;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            bail!("ssh ended before the tunnel opened ({status})");
        }
        if TcpStream::connect_timeout(&addr, POLL).is_ok() {
            break;
        }
        if Instant::now() >= deadline {
            bail!("the tunnel did not open within {}s", OPEN_TIMEOUT.as_secs());
        }
        std::thread::sleep(POLL);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.get(&format!("http://127.0.0.1:{port}{route}"));
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let mut resp = req.call().context("nothing answered through the tunnel")?;
    let status = resp.status().as_u16();
    if status == 401 {
        return Err(refusal(resp.body_mut().read_json().ok().as_ref()));
    }
    if status != 200 {
        bail!("the daemon answered {status}");
    }
    let body: serde_json::Value = resp
        .body_mut()
        .read_json()
        .context("the daemon's answer is not JSON")?;
    body.get(field)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("the daemon's answer has no {field}"))
}

/// Why a daemon answered 401 with `body`, which is `None` when it is not JSON.
fn refusal(body: Option<&serde_json::Value>) -> anyhow::Error {
    let code = body.and_then(|b| b.pointer("/failure/code")?.as_str());
    if code == Some(DaemonFailure::SetupCodeRequired.code()) {
        return SetupPending.into();
    }
    anyhow!("a daemon answers there, but it refused this account's access token")
}

/// End the probe's `ssh` and return the last line it wrote.
fn end(mut child: Child) -> Option<String> {
    if let Err(e) = child.kill() {
        tracing::debug!(error = %e, "the probe ssh had already ended");
    }
    if let Err(e) = child.wait() {
        tracing::debug!(error = %e, "could not reap the probe ssh");
    }
    let mut text = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        if let Err(e) = stderr.read_to_string(&mut text) {
            tracing::debug!(error = %e, "could not read the probe ssh output");
        }
    }
    text.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_the_setup_refusal_names_the_setup() {
        let pending = json!({ "failure": { "code": "setup-code-required" } });
        assert!(refusal(Some(&pending)).is::<SetupPending>());
        let other = json!({ "failure": { "code": "vault-closed" } });
        for body in [Some(&other), None] {
            assert!(!refusal(body).is::<SetupPending>(), "{body:?}");
        }
    }
}
