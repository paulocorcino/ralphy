//! The server of an events URL. A saved token goes only to the server it was
//! saved for (ADR-0019 §10).

use std::net::IpAddr;

use anyhow::{bail, Context, Result};
use ureq::http::uri::Authority;
use ureq::http::Uri;

/// The scheme, host and port of a URL, read by the parser of the HTTP client,
/// so both see the same server.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Server {
    https: bool,
    host: String,
    port: u16,
}

impl Server {
    /// The server of `url`. The error does not quote the URL: it can hold a
    /// password.
    pub(crate) fn of(url: &str) -> Result<Self> {
        let refused = "events.url must be a valid http:// or https:// address";
        let uri: Uri = url.parse().context(refused)?;
        let https = match uri.scheme_str() {
            Some("https") => true,
            Some("http") => false,
            _ => bail!("{refused}"),
        };
        let authority = uri.authority().context(refused)?;
        let host = authority.host().to_ascii_lowercase();
        if host.is_empty() {
            bail!("{refused}");
        }
        let port = port_of(authority, https).context(refused)?;
        Ok(Self { https, host, port })
    }

    /// The host that a token would reach in clear text: plain `http` to another
    /// machine.
    pub(crate) fn cleartext_remote_host(&self) -> Option<&str> {
        let bare = self.host.trim_matches(['[', ']']);
        let is_local =
            bare == "localhost" || bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
        (!self.https && !is_local).then_some(bare)
    }
}

/// The address with no path and no user: safe to show, unlike the URL.
impl std::fmt::Display for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let scheme = if self.https { "https" } else { "http" };
        write!(f, "{scheme}://{}:{}", self.host, self.port)
    }
}

/// The port of `authority`, or the one of the scheme; `None` for a port that is
/// not a number up to 65535, which [`Authority::port`] reads as no port.
fn port_of(authority: &Authority, https: bool) -> Option<u16> {
    let after_user = authority.as_str().rsplit('@').next()?;
    match after_user.strip_prefix(authority.host())? {
        "" | ":" => Some(if https { 443 } else { 80 }),
        port => port.strip_prefix(':')?.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: &str, b: &str) -> bool {
        Server::of(a).unwrap() == Server::of(b).unwrap()
    }

    #[test]
    fn a_server_is_the_scheme_the_host_and_the_port() {
        let url = "https://sink.example/hook";
        assert!(same(url, "https://SINK.example:443/other?x=1"));
        assert!(same("http://sink.example", "http://sink.example:80/"));
        for other in [
            "http://sink.example/hook",
            "https://evil.example/hook",
            "https://sink.example:8443/hook",
            "https://sink.example@evil.example/hook",
        ] {
            assert!(!same(url, other), "{other}");
        }
    }

    #[test]
    fn a_server_shows_no_user_password_or_path() {
        let server = Server::of("https://me:pw@Sink.example/hook?key=1").unwrap();
        assert_eq!(server.to_string(), "https://sink.example:443");
    }

    #[test]
    fn an_address_with_no_server_is_refused() {
        for url in [
            "x",
            "/hook",
            "sink.example/hook",
            "ftp://sink.example/",
            "https://",
            "https:///hook",
            "https://sink.example:99999/",
            " https://sink.example/",
        ] {
            let error = Server::of(url).expect_err(url).to_string();
            assert!(error.starts_with("events.url must be"), "{url}: {error}");
        }
    }

    /// The warning about clear text (audit F14) is for one case: `http` to a
    /// host that is not this machine.
    #[test]
    fn only_plain_http_to_another_machine_is_clear_text() {
        let host = |url: &str| {
            let server = Server::of(url).unwrap();
            server.cleartext_remote_host().map(str::to_owned)
        };
        for (url, remote) in [
            ("http://sink.example/hook", "sink.example"),
            ("http://10.0.0.7:8080/hook", "10.0.0.7"),
            ("http://user:pw@sink.example/x", "sink.example"),
            ("http://[2001:db8::1]:9/x", "2001:db8::1"),
            ("http://127.example/x", "127.example"),
        ] {
            assert_eq!(host(url).as_deref(), Some(remote), "{url}");
        }
        for url in [
            "https://sink.example/hook",
            "http://localhost:7257/hook",
            "http://127.0.0.1/hook",
            "http://[::1]:9/hook",
        ] {
            assert_eq!(host(url), None, "{url}");
        }
    }
}
