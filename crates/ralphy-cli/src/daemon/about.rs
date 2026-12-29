//! A read from the daemon of a store, on its socket when it has one. The TCP port of a
//! daemon that serves only its socket belongs to the daemon of another account.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;

const TIMEOUT: Duration = Duration::from_secs(5);
/// A list of consoles is a few kilobytes.
const REPLY_CAP: u64 = 4 * 1024 * 1024;

/// The version that the daemon of `store` answers with.
pub(super) fn version(store: &Path, port: u16) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct About {
        version: String,
    }
    get::<About>(store, port, "/api/about").map(|about| about.version)
}

/// The JSON reply of the daemon of `store` to `GET <path>`. Without a daemon of this account the
/// request carries no token: another account can hold the port.
pub(crate) fn get<T: DeserializeOwned>(store: &Path, port: u16, path: &str) -> Result<T> {
    let own = super::describe::own_daemon_alive(store);
    let token = if own {
        ralphy_daemon::auth::loopback_token(store)?
    } else {
        None
    };
    let mut reply = reply_to(store, port, path, token.as_deref())?;
    // A daemon that started with an older policy still asks for the token.
    if own && token.is_none() && status_of(&reply) == "401" {
        let stored = ralphy_daemon::auth::stored_token(store)?;
        reply = reply_to(store, port, path, stored.as_deref())?;
    }
    body_of(&reply)
}

fn reply_to(store: &Path, port: u16, path: &str, token: Option<&str>) -> Result<String> {
    #[cfg(unix)]
    if let Some(socket) = connect_to_socket(store) {
        return ask(socket, path, token);
    }
    let addr = super::locate::daemon_address(store, port);
    let stream = TcpStream::connect_timeout(&addr, TIMEOUT).context("connecting to the daemon")?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    ask(stream, path, token)
}

#[cfg(unix)]
fn connect_to_socket(store: &Path) -> Option<std::os::unix::net::UnixStream> {
    let path = ralphy_daemon::socket::socket_path(store);
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let stream = std::os::unix::net::UnixStream::connect(path).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    Some(stream)
}

/// HTTP/1.0: the daemon sends the body whole and closes the connection after it. The request
/// names no host: a daemon on an address of the network refuses the name `localhost`.
fn ask(mut stream: impl Read + Write, path: &str, token: Option<&str>) -> Result<String> {
    let bearer = token.map_or_else(String::new, |t| format!("Authorization: Bearer {t}\r\n"));
    let request = format!("GET {path} HTTP/1.0\r\n{bearer}\r\n");
    stream
        .write_all(request.as_bytes())
        .with_context(|| format!("asking the daemon for {path}"))?;
    let mut reply = String::new();
    stream
        .take(REPLY_CAP)
        .read_to_string(&mut reply)
        .with_context(|| format!("reading {path}"))?;
    Ok(reply)
}

fn status_of(reply: &str) -> &str {
    reply.split(' ').nth(1).unwrap_or_default()
}

fn body_of<T: DeserializeOwned>(reply: &str) -> Result<T> {
    let (_, body) = reply
        .split_once("\r\n\r\n")
        .context("the daemon did not answer with HTTP")?;
    let status = status_of(reply);
    if status != "200" {
        bail!("the daemon answered {status}");
    }
    serde_json::from_str(body).context("the answer of the daemon is not the expected JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_reply_of_200_gives_its_body() {
        let reply = |status: &str| format!("HTTP/1.0 {status}\r\nserver: x\r\n\r\n[1,2]");
        let body: Vec<u32> = body_of(&reply("200 OK")).expect("a body");
        assert_eq!(body, [1, 2]);
        let refused = body_of::<Vec<u32>>(&reply("401 Unauthorized")).expect_err("no body");
        assert_eq!(refused.to_string(), "the daemon answered 401");
    }
}
