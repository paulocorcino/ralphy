//! The bearer that a command of this CLI sends to the daemon of this computer: the token, only
//! when that daemon asks for one. A token that does not open stops no command here.
// ADR-0109 D3, D5.

use std::sync::Once;

use anyhow::Result;
use ralphy_daemon::auth;

/// One command can ask the daemon many times, and warns once.
static WARNED: Once = Once::new();

/// The token this process sends, or why it sends none.
pub(crate) struct Bearer {
    token: Option<String>,
    /// Why the token of the store does not open.
    closed: Option<String>,
}

/// The bearer for the daemon of this computer, whose token stays closed when it asks for none.
pub(crate) fn of_this_computer() -> Bearer {
    Bearer::of(auth::store_dir().and_then(|store| auth::loopback_token(&store)))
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
            .unwrap_or_else(|| anyhow::anyhow!("the daemon answered {status}"))
    }

    /// The error of a daemon that needs the token and got none: it names the token that does
    /// not open.
    pub(crate) fn missed(&self, status: u16) -> Option<anyhow::Error> {
        let why = self.closed.as_ref().filter(|_| status == 401)?;
        Some(anyhow::anyhow!("the daemon answered 401: {why}"))
    }

    /// The token itself, for a request that the daemon reads only with one; `None` when the
    /// daemon asks for none.
    pub(crate) fn token(self) -> Result<Option<String>> {
        match self.closed {
            Some(why) => Err(anyhow::Error::msg(why)),
            None => Ok(self.token),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The daemon reads a request with no bearer as one of the operator.
    #[test]
    fn a_request_that_needs_the_token_fails_without_it() {
        let closed = Bearer::of(Err(anyhow::anyhow!("closed")));
        assert_eq!(closed.token().expect_err("no token").to_string(), "closed");
    }
}
