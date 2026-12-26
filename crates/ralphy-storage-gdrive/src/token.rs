//! The token file, the refresh of its token and its revoke.

use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ralphy_cloud_storage::StorageError;
use serde::{Deserialize, Serialize};

use crate::http;
use crate::{Client, Endpoints, ReadSecret, WriteSecret};

const VERSION: u32 = 1;
/// Google drops a refresh token unused for six months; the daemon checks once a day.
const REFRESH_AFTER: SignedDuration = SignedDuration::from_hours(25 * 24);
/// Google's access token lives one hour; it is renewed ten minutes before.
const ACCESS_LIFETIME: Duration = Duration::from_mins(50);

/// An access token. It lives in memory only: never in the token file, a `Debug` or an error.
pub(crate) struct Access {
    token: String,
    until: Instant,
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access").finish_non_exhaustive()
    }
}

impl Access {
    pub(crate) fn new(token: String) -> Self {
        Self {
            token,
            until: Instant::now() + ACCESS_LIFETIME,
        }
    }

    pub(crate) fn is_fresh(&self) -> bool {
        Instant::now() < self.until
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }
}

/// The content of the sealed secret of the refresh token.
#[derive(Serialize, Deserialize)]
pub(crate) struct TokenFile {
    pub(crate) version: u32,
    pub(crate) refresh_token: String,
    pub(crate) account: String,
    /// RFC 3339.
    pub(crate) refreshed_at: String,
}

impl std::fmt::Debug for TokenFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenFile")
            .field("account", &self.account)
            .field("refreshed_at", &self.refreshed_at)
            .finish_non_exhaustive()
    }
}

impl TokenFile {
    pub(crate) fn new(refresh_token: String, account: String) -> Self {
        Self {
            version: VERSION,
            refresh_token,
            account,
            refreshed_at: Timestamp::now().to_string(),
        }
    }

    /// The token file; `None` only when the secret does not exist. A secret that does not
    /// open or does not read is refused, with its reason and none of its bytes.
    pub(crate) fn read(read: &ReadSecret) -> Result<Option<Self>, StorageError> {
        let refused = |why: &str| StorageError::Refused(format!("the token file {why}"));
        let Some(bytes) = read().map_err(|e| refused(&format!("does not open: {e:#}")))? else {
            return Ok(None);
        };
        serde_json::from_slice::<Self>(&bytes)
            .ok()
            .filter(|file| file.version == VERSION && file.refreshed().is_some())
            .map(Some)
            .ok_or_else(|| refused("does not read: connect Google Drive again"))
    }

    pub(crate) fn save(&self, write: &WriteSecret) -> Result<(), StorageError> {
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| StorageError::Refused(format!("the token file: {e}")))?;
        write(Some(&bytes))
            .map_err(|e| StorageError::Refused(format!("writing the token file: {e:#}")))
    }

    fn refreshed(&self) -> Option<Timestamp> {
        self.refreshed_at.parse().ok()
    }

    /// True when the last refresh is older than 25 days, or its time cannot be read.
    pub(crate) fn is_due(&self) -> bool {
        self.refreshed()
            .is_none_or(|at| Timestamp::now().duration_since(at) > REFRESH_AFTER)
    }
}

#[derive(Deserialize)]
struct Refreshed {
    access_token: String,
    /// Google may rotate the refresh token.
    refresh_token: Option<String>,
}

/// Trades the refresh token for an access token, and stamps the file.
pub(crate) fn refresh(
    agent: &ureq::Agent,
    endpoints: &Endpoints,
    client: &Client,
    file: &mut TokenFile,
) -> Result<Access, StorageError> {
    let form = [
        ("client_id", client.id.as_str()),
        ("client_secret", client.secret.as_str()),
        ("refresh_token", file.refresh_token.as_str()),
        ("grant_type", "refresh_token"),
    ];
    let reply = http::post_form(agent, &endpoints.token(), &form)?;
    if !reply.is_success() {
        return Err(reply.failure("the token refresh"));
    }
    let answer: Refreshed = reply.json("the token refresh answer")?;
    if let Some(rotated) = answer.refresh_token {
        file.refresh_token = rotated;
    }
    file.refreshed_at = Timestamp::now().to_string();
    Ok(Access::new(answer.access_token))
}

/// The e-mail address of the account the access token belongs to.
pub(crate) fn account(
    agent: &ureq::Agent,
    endpoints: &Endpoints,
    access_token: &str,
) -> Result<String, StorageError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct User {
        email_address: String,
    }
    #[derive(Deserialize)]
    struct About {
        user: User,
    }
    let reply = http::get_bearer(agent, &endpoints.about(), access_token)?;
    if !reply.is_success() {
        return Err(reply.failure("the account request"));
    }
    let about: About = reply.json("the account answer")?;
    Ok(about.user.email_address)
}

/// Revokes the grant; a token Google no longer knows is revoked already.
pub(crate) fn revoke(
    agent: &ureq::Agent,
    endpoints: &Endpoints,
    refresh_token: &str,
) -> Result<(), StorageError> {
    let reply = http::post_form(agent, &endpoints.revoke(), &[("token", refresh_token)])?;
    if reply.is_success() || reply.oauth_error() == "invalid_token" {
        return Ok(());
    }
    Err(reply.failure("the revoke request"))
}
