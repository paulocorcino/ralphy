//! The bearer that a command of this CLI sends to the daemon of this computer: the token, only
//! when that daemon asks for one. A token that does not open stops no command here.
// ADR-0109 D3, D5.

use std::sync::Once;

use anyhow::{bail, Result};
use ralphy_daemon::auth;

/// One command can ask the daemon many times, and warns once.
static WARNED: Once = Once::new();

pub(crate) type Reply = ureq::http::Response<ureq::Body>;

/// The daemon gave another status than the command wants.
#[derive(Debug, thiserror::Error)]
#[error("the daemon answered {0}")]
pub(crate) struct Answered(pub(crate) u16);

/// The token this process sends, or why it sends none.
pub(crate) struct Bearer {
    token: Option<String>,
    /// Why the token of the store does not open.
    closed: Option<String>,
}

/// The bearer for the daemon of this computer, whose token stays closed when it asks for none.
fn of_this_computer() -> Bearer {
    Bearer::of(auth::store_dir().and_then(|store| {
        let token = auth::loopback_token(&store)?;
        for_own_daemon(token, || super::describe::own_daemon_alive(&store))
    }))
}

/// `token`, only while the daemon of the store runs: another account can hold its port, and
/// would read the token.
fn for_own_daemon(token: Option<String>, alive: impl FnOnce() -> bool) -> Result<Option<String>> {
    if token.is_some() && !alive() {
        bail!("the daemon does not run: start it with `ralphy daemon`");
    }
    Ok(token)
}

/// The reply of the daemon of this computer to `send`, and the bearer it came with. A daemon that
/// started with an older policy asks for a token that the store asks for no more: then the request
/// is sent once more, with the stored token. Another program can hold the port and answer 401, so
/// the token stays closed when the daemon of the store does not run.
pub(crate) fn ask<E>(send: impl Fn(&Bearer) -> Result<Reply, E>) -> Result<(Reply, Bearer), E> {
    ask_with(of_this_computer(), of_a_running_daemon, send)
}

/// The stored token, for the daemon of the store; `None` when that daemon does not run.
fn of_a_running_daemon() -> Option<Bearer> {
    let store = auth::store_dir().ok()?;
    super::describe::own_daemon_alive(&store).then(|| Bearer::of(auth::stored_token(&store)))
}

fn ask_with<E>(
    first: Bearer,
    stored: impl FnOnce() -> Option<Bearer>,
    send: impl Fn(&Bearer) -> Result<Reply, E>,
) -> Result<(Reply, Bearer), E> {
    let reply = send(&first)?;
    let none_asked = first.token.is_none() && first.closed.is_none();
    if reply.status().as_u16() != 401 || !none_asked {
        return Ok((reply, first));
    }
    let Some(bearer) = stored() else {
        return Ok((reply, first));
    };
    if bearer.token.is_none() {
        return Ok((reply, bearer));
    }
    Ok((send(&bearer)?, bearer))
}

impl Bearer {
    fn of(read: Result<Option<String>>) -> Bearer {
        match read {
            Ok(token) => Bearer {
                token: token.filter(|t| !t.is_empty()),
                closed: None,
            },
            Err(e) => {
                let error = format!("{e:#}");
                WARNED.call_once(|| tracing::warn!(error, "the daemon is asked with no token"));
                Bearer {
                    token: None,
                    closed: Some(error),
                }
            }
        }
    }

    /// `req`, with this bearer when there is one.
    pub(crate) fn on<B>(&self, req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        match &self.token {
            Some(token) => req.header("Authorization", &format!("Bearer {token}")),
            None => req,
        }
    }

    /// The error of the reply `status`, which is not the one the command wants.
    pub(crate) fn refused(&self, status: u16) -> anyhow::Error {
        self.missed(status)
            .unwrap_or_else(|| Answered(status).into())
    }

    /// The error of a daemon that needs the token and got none: it names the token that does
    /// not open.
    pub(crate) fn missed(&self, status: u16) -> Option<anyhow::Error> {
        let why = self.closed.as_ref().filter(|_| status == 401)?;
        Some(anyhow::anyhow!("the daemon answered 401: {why}"))
    }

    /// The token itself, for a request that the daemon reads only with one; `None` when the
    /// daemon asks for none.
    pub(crate) fn token(&self) -> Result<Option<&str>> {
        match &self.closed {
            Some(why) => Err(anyhow::Error::msg(why.clone())),
            None => Ok(self.token.as_deref()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_stays_closed_while_the_daemon_of_the_store_does_not_run() {
        let token = || Some("stored".to_owned());
        assert!(for_own_daemon(token(), || false).is_err());
        assert_eq!(for_own_daemon(token(), || true).expect("open"), token());
        // A daemon that asks for no token is asked without one, as before.
        assert_eq!(for_own_daemon(None, || false).expect("open"), None);
    }

    #[test]
    fn a_daemon_that_needs_the_token_names_why_it_does_not_open() {
        let closed = Bearer::of(Err(anyhow::anyhow!("the daemon token cannot be used: why")));
        assert_eq!(
            closed.refused(401).to_string(),
            "the daemon answered 401: the daemon token cannot be used: why"
        );
        // Another refusal is not about the token.
        assert_eq!(closed.refused(500).to_string(), "the daemon answered 500");
        let wrong = Bearer::of(Ok(Some("a token".to_owned())));
        assert_eq!(wrong.refused(401).to_string(), "the daemon answered 401");
    }

    /// How many times a daemon that answers `status` is asked, and the bearer of the last reply.
    fn asked(
        status: u16,
        first: Option<&str>,
        stored: Option<Result<Option<String>>>,
    ) -> (usize, Bearer) {
        let sent = std::cell::Cell::new(0);
        let first = Bearer::of(Ok(first.map(str::to_owned)));
        let (reply, bearer) = ask_with(
            first,
            || stored.map(Bearer::of),
            |_| {
                sent.set(sent.get() + 1);
                let body = ureq::Body::builder().data("");
                ureq::http::Response::builder().status(status).body(body)
            },
        )
        .expect("a reply");
        assert_eq!(reply.status().as_u16(), status);
        (sent.get(), bearer)
    }

    #[test]
    fn the_stored_token_is_sent_once_to_a_daemon_that_asks_for_it() {
        let stored = || Some(Ok(Some("stored".to_owned())));
        let (sent, bearer) = asked(401, None, stored());
        assert_eq!((sent, bearer.token.as_deref()), (2, Some("stored")));
        // A daemon that asks for nothing leaves the token closed.
        let (sent, bearer) = asked(200, None, stored());
        assert_eq!((sent, bearer.token), (1, None));
        let (sent, bearer) = asked(401, Some("sent"), stored());
        assert_eq!((sent, bearer.token.as_deref()), (1, Some("sent")));
        let (sent, bearer) = asked(401, None, Some(Err(anyhow::anyhow!("why"))));
        let refused = bearer.refused(401).to_string();
        assert_eq!(
            (sent, refused.as_str()),
            (1, "the daemon answered 401: why")
        );
        // The daemon of the store does not run: another program answers.
        let (sent, bearer) = asked(401, None, None);
        assert_eq!((sent, bearer.token), (1, None));
    }

    /// The daemon reads a request with no bearer as one of the operator.
    #[test]
    fn a_request_that_needs_the_token_fails_without_it() {
        let closed = Bearer::of(Err(anyhow::anyhow!("closed")));
        assert_eq!(closed.token().expect_err("no token").to_string(), "closed");
    }
}
