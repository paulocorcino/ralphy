//! The OAuth device flow: ask for a code, then poll until the operator grants it.

use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ralphy_cloud_storage::{Connection, StorageError};
use serde::Deserialize;

use crate::http::{self, Reply};
use crate::{Client, Endpoints};

/// The only scope: the files Ralphy made itself.
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// What `slow_down` adds to the interval, by RFC 8628 §3.5.
const SLOW_DOWN: Duration = Duration::from_secs(5);

/// A code the operator has not entered yet.
pub(crate) struct Pending {
    device_code: String,
    user_code: String,
    verify_url: String,
    expires_at: Timestamp,
    interval: Duration,
    next_poll: Instant,
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("user_code", &self.user_code)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Pending {
    pub(crate) fn connection(&self) -> Connection {
        Connection::Waiting {
            user_code: self.user_code.clone(),
            verify_url: self.verify_url.clone(),
            expires_at: self.expires_at,
        }
    }

    pub(crate) fn is_expired(&self) -> bool {
        Timestamp::now() >= self.expires_at
    }

    pub(crate) fn is_due(&self) -> bool {
        Instant::now() >= self.next_poll
    }
}

#[derive(Deserialize)]
struct CodeAnswer {
    device_code: String,
    user_code: String,
    // Google names it `verification_url`; RFC 8628 names it `verification_uri`.
    #[serde(alias = "verification_uri")]
    verification_url: String,
    expires_in: i64,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_interval() -> u64 {
    5
}

pub(crate) fn request_code(
    agent: &ureq::Agent,
    endpoints: &Endpoints,
    client: &Client,
) -> Result<Pending, StorageError> {
    let form = [("client_id", client.id.as_str()), ("scope", SCOPE)];
    let reply = http::post_form(agent, &endpoints.device_code(), &form)?;
    if !reply.is_success() {
        return Err(reply.failure("the device code request"));
    }
    let answer: CodeAnswer = reply.json("the device code answer")?;
    let interval = Duration::from_secs(answer.interval);
    let expires_at = Timestamp::now()
        .checked_add(SignedDuration::from_secs(answer.expires_in))
        .map_err(|e| StorageError::BadAnswer(format!("the code lifetime: {e}")))?;
    Ok(Pending {
        device_code: answer.device_code,
        user_code: answer.user_code,
        verify_url: answer.verification_url,
        expires_at,
        interval,
        next_poll: Instant::now() + interval,
    })
}

/// The tokens of a granted code.
#[derive(Deserialize)]
pub(crate) struct Granted {
    pub(crate) access_token: String,
    pub(crate) refresh_token: String,
}

impl std::fmt::Debug for Granted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Granted").finish_non_exhaustive()
    }
}

/// What one poll learned.
#[derive(Debug)]
pub(crate) enum Poll {
    Wait,
    Expired,
    Denied,
    Granted(Granted),
}

/// Polls once; a poll that fails on the network is `Wait`, so the next one tries again.
pub(crate) fn poll(
    agent: &ureq::Agent,
    endpoints: &Endpoints,
    client: &Client,
    pending: &mut Pending,
) -> Result<Poll, StorageError> {
    let form = [
        ("client_id", client.id.as_str()),
        ("client_secret", client.secret.as_str()),
        ("device_code", pending.device_code.as_str()),
        ("grant_type", DEVICE_GRANT),
    ];
    let reply = http::post_form(agent, &endpoints.token(), &form);
    pending.next_poll = Instant::now() + pending.interval;
    match reply {
        Err(StorageError::Unreachable(_)) => Ok(Poll::Wait),
        Err(e) => Err(e),
        Ok(reply) if reply.is_success() => Ok(Poll::Granted(reply.json("the token answer")?)),
        Ok(reply) => refused(&reply, pending),
    }
}

fn refused(reply: &Reply, pending: &mut Pending) -> Result<Poll, StorageError> {
    match reply.oauth_error().as_str() {
        "authorization_pending" => Ok(Poll::Wait),
        "slow_down" => {
            pending.interval += SLOW_DOWN;
            pending.next_poll = Instant::now() + pending.interval;
            Ok(Poll::Wait)
        }
        "expired_token" => Ok(Poll::Expired),
        "access_denied" => Ok(Poll::Denied),
        _ => Err(reply.failure("the token request")),
    }
}
