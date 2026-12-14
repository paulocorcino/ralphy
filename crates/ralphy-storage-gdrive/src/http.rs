//! The one HTTP agent of the adapter: a timeout on every call, a cap on every body,
//! and only `https`, or `http` to a loopback address for the tests.

use std::time::Duration;

use ralphy_cloud_storage::StorageError;
use serde::de::DeserializeOwned;
use serde::Deserialize;

const TIMEOUT: Duration = Duration::from_secs(30);
/// A vault file may pass 20 MB.
pub(crate) const BODY_CAP: u64 = 64 * 1024 * 1024;
const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

pub(crate) fn agent() -> ureq::Agent {
    agent_with(TIMEOUT)
}

pub(crate) fn agent_with(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        // An OAuth failure is explained in the body of a 4xx answer.
        .http_status_as_error(false)
        // ureq 3 reads HTTPS_PROXY by default; Ralphy never has (#443).
        .proxy(None)
        .build()
        .into()
}

/// Refuses a base URL that is not `https`, unless it is `http` to a loopback host.
pub(crate) fn check_base(base: &str) -> Result<(), StorageError> {
    if has_userinfo(base) {
        return Err(StorageError::Refused(format!("{base:?} holds a user name")));
    }
    if base.starts_with("https://") || is_loopback_http(base) {
        return Ok(());
    }
    Err(StorageError::Refused(format!(
        "{base:?} is not an https address"
    )))
}

/// The host and port of a URL: the text between `://` and the path, query or fragment.
fn authority(base: &str) -> &str {
    let rest = base.split_once("://").map_or(base, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

fn has_userinfo(base: &str) -> bool {
    authority(base).contains('@')
}

fn is_loopback_http(base: &str) -> bool {
    if !base.starts_with("http://") {
        return false;
    }
    let authority = authority(base);
    LOOPBACK_HOSTS.iter().any(|host| {
        authority
            .strip_prefix(host)
            .is_some_and(|port| port.is_empty() || port.starts_with(':'))
    })
}

/// The status and the body of one answer.
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
    /// The `Location` header: the session address of a resumable upload.
    pub(crate) location: Option<String>,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The body may hold a token.
        f.debug_struct("Reply")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Reply {
    pub(crate) fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Reads a 2xx body into `T`; a missing field is `BadAnswer`.
    pub(crate) fn json<T: DeserializeOwned>(&self, what: &str) -> Result<T, StorageError> {
        serde_json::from_slice(&self.body)
            .map_err(|e| StorageError::BadAnswer(format!("{what}: {e}")))
    }

    /// The OAuth `error` field of a failed answer, or the empty string.
    pub(crate) fn oauth_error(&self) -> String {
        #[derive(Deserialize)]
        struct Failure {
            error: String,
        }
        serde_json::from_slice::<Failure>(&self.body).map_or_else(|_| String::new(), |f| f.error)
    }

    /// An error built from the status and the `error` field only: the rest of a body
    /// may echo a token.
    pub(crate) fn failure(&self, what: &str) -> StorageError {
        StorageError::Refused(format!(
            "{what} answered {}: {}",
            self.status,
            self.oauth_error()
        ))
    }
}

pub(crate) fn post_form(
    agent: &ureq::Agent,
    url: &str,
    form: &[(&str, &str)],
) -> Result<Reply, StorageError> {
    let answer = agent.post(url).send_form(form.iter().copied());
    read(answer, url)
}

pub(crate) fn get_bearer(
    agent: &ureq::Agent,
    url: &str,
    token: &str,
) -> Result<Reply, StorageError> {
    let answer = agent
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .call();
    read(answer, url)
}

fn read(
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    url: &str,
) -> Result<Reply, StorageError> {
    read_capped(answer, url, BODY_CAP)
}

/// Reads an answer whose body may hold at most `cap` bytes.
pub(crate) fn read_capped(
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    url: &str,
    cap: u64,
) -> Result<Reply, StorageError> {
    let mut answer = answer.map_err(|e| StorageError::Unreachable(format!("{url}: {e}")))?;
    let status = answer.status().as_u16();
    let location = answer
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = answer
        .body_mut()
        .with_config()
        .limit(cap)
        .read_to_vec()
        .map_err(|e| StorageError::BadAnswer(format!("{url}: {e}")))?;
    Ok(Reply {
        status,
        body,
        location,
    })
}
