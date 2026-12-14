//! The Google Drive storage provider (ADR-0103): the cloud storage port over the OAuth
//! device flow and the Drive API v3. The refresh token is a secret Ralphy owns (ADR-0072
//! D7): it is written owner-only through the writer the composition root gives.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use ralphy_cloud_storage::{CloudStorage, Connection, Key, Meta, Object, Space, StorageError};

mod device;
mod drive;
mod http;
mod token;

use device::{Pending, Poll};
use token::{Access, TokenFile};

/// Writes a secret file that only its owner may read.
pub type WriteSecret = fn(&Path, &[u8]) -> anyhow::Result<()>;

/// The base addresses of the OAuth server and of the Drive API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    oauth: String,
    api: String,
}

impl Endpoints {
    pub fn google() -> Self {
        Self {
            oauth: "https://oauth2.googleapis.com".to_owned(),
            api: "https://www.googleapis.com".to_owned(),
        }
    }

    /// Only an `https` base is accepted, or an `http` one on a loopback address.
    pub fn new(oauth: &str, api: &str) -> Result<Self, StorageError> {
        http::check_base(oauth)?;
        http::check_base(api)?;
        Ok(Self {
            oauth: oauth.trim_end_matches('/').to_owned(),
            api: api.trim_end_matches('/').to_owned(),
        })
    }

    fn device_code(&self) -> String {
        format!("{}/device/code", self.oauth)
    }

    fn token(&self) -> String {
        format!("{}/token", self.oauth)
    }

    fn revoke(&self) -> String {
        format!("{}/revoke", self.oauth)
    }

    fn about(&self) -> String {
        format!("{}/drive/v3/about?fields=user(emailAddress)", self.api)
    }
}

/// The OAuth client of Ralphy. Google says the secret of an installed app is not secret.
#[derive(Clone)]
pub struct Client {
    id: String,
    secret: String,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new(id: &str, secret: &str) -> Self {
        Self {
            id: id.to_owned(),
            secret: secret.to_owned(),
        }
    }

    /// The client the release build embeds; `None` in a build without it.
    pub fn embedded() -> Option<Self> {
        Self::from_build(
            option_env!("RALPHY_GDRIVE_CLIENT_ID"),
            option_env!("RALPHY_GDRIVE_CLIENT_SECRET"),
        )
    }

    /// A blank value is absent: CI passes an unset secret as the empty string.
    fn from_build(id: Option<&str>, secret: Option<&str>) -> Option<Self> {
        Some(Self::new(non_blank(id)?, non_blank(secret)?))
    }
}

fn non_blank(value: Option<&str>) -> Option<&str> {
    value.filter(|v| !v.trim().is_empty())
}

/// Where the device flow stands.
#[derive(Debug)]
enum Flow {
    Idle,
    Waiting(Pending),
    Expired,
}

/// The Google Drive adapter of the cloud storage port.
pub struct GoogleDrive {
    endpoints: Endpoints,
    client: Client,
    token_path: PathBuf,
    write_secret: WriteSecret,
    agent: ureq::Agent,
    flow: Mutex<Flow>,
    access: Mutex<Option<Access>>,
    body_cap: u64,
    layout_ready: AtomicBool,
}

impl std::fmt::Debug for GoogleDrive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleDrive")
            .field("endpoints", &self.endpoints)
            .field("client", &self.client)
            .field("token_path", &self.token_path)
            .field("flow", &self.flow)
            .finish_non_exhaustive()
    }
}

impl GoogleDrive {
    pub fn new(
        endpoints: Endpoints,
        client: Client,
        token_path: PathBuf,
        write_secret: WriteSecret,
    ) -> Self {
        Self {
            endpoints,
            client,
            token_path,
            write_secret,
            agent: http::agent(),
            flow: Mutex::new(Flow::Idle),
            access: Mutex::new(None),
            body_cap: http::BODY_CAP,
            layout_ready: AtomicBool::new(false),
        }
    }

    fn flow(&self) -> Result<MutexGuard<'_, Flow>, StorageError> {
        self.flow
            .lock()
            .map_err(|e| StorageError::Refused(format!("the adapter state: {e}")))
    }

    /// Polls a waiting code once its interval has passed; `Some` is the next state.
    fn advance(&self, pending: &mut Pending) -> Result<(Option<Flow>, Connection), StorageError> {
        if pending.is_expired() {
            return Ok((Some(Flow::Expired), Connection::CodeExpired));
        }
        if !pending.is_due() {
            return Ok((None, pending.connection()));
        }
        match device::poll(&self.agent, &self.endpoints, &self.client, pending)? {
            Poll::Wait => Ok((None, pending.connection())),
            Poll::Expired => Ok((Some(Flow::Expired), Connection::CodeExpired)),
            Poll::Denied => Ok((Some(Flow::Idle), Connection::Disconnected)),
            Poll::Granted(granted) => {
                let account = token::account(&self.agent, &self.endpoints, &granted.access_token)?;
                TokenFile::new(granted.refresh_token, account.clone())
                    .save(&self.token_path, self.write_secret)?;
                *self.access()? = Some(Access::new(granted.access_token));
                Ok((Some(Flow::Idle), Connection::Connected { account }))
            }
        }
    }

    /// The connection the token file holds; refreshes a token that is due.
    fn stored(&self) -> Result<Connection, StorageError> {
        let Some(mut file) = TokenFile::read(&self.token_path) else {
            return Ok(Connection::Disconnected);
        };
        if file.is_due() {
            let fresh = token::refresh(&self.agent, &self.endpoints, &self.client, &mut file)?;
            file.save(&self.token_path, self.write_secret)?;
            *self.access()? = Some(fresh);
        }
        Ok(Connection::Connected {
            account: file.account,
        })
    }

    fn access(&self) -> Result<MutexGuard<'_, Option<Access>>, StorageError> {
        self.access
            .lock()
            .map_err(|e| StorageError::Refused(format!("the adapter state: {e}")))
    }

    /// The held access token, or a new one from the refresh token of the file.
    fn access_token(&self) -> Result<String, StorageError> {
        let mut access = self.access()?;
        if let Some(held) = access.as_ref().filter(|a| a.is_fresh()) {
            return Ok(held.token().to_owned());
        }
        let mut file = TokenFile::read(&self.token_path).ok_or(StorageError::NotConnected)?;
        let fresh = token::refresh(&self.agent, &self.endpoints, &self.client, &mut file)?;
        file.save(&self.token_path, self.write_secret)?;
        let token = fresh.token().to_owned();
        *access = Some(fresh);
        Ok(token)
    }

    /// Runs a file verb; when Drive refuses the access token, once more with a new one.
    fn with_drive<T>(
        &self,
        verb: impl Fn(&drive::Session<'_>) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        match self.run_drive(&verb) {
            Err(StorageError::NotConnected) => {
                *self.access()? = None;
                self.run_drive(&verb)
            }
            other => other,
        }
    }

    fn run_drive<T>(
        &self,
        verb: &impl Fn(&drive::Session<'_>) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let session = drive::Session {
            agent: &self.agent,
            api: &self.endpoints.api,
            bearer: format!("Bearer {}", self.access_token()?),
            body_cap: self.body_cap,
            layout_ready: &self.layout_ready,
        };
        verb(&session)
    }

    fn forget_token(&self) -> Result<(), StorageError> {
        match std::fs::remove_file(&self.token_path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(StorageError::Refused(format!(
                "removing the token file: {e}"
            ))),
        }
    }
}

impl CloudStorage for GoogleDrive {
    fn connect(&self) -> Result<Connection, StorageError> {
        let pending = device::request_code(&self.agent, &self.endpoints, &self.client)?;
        let connection = pending.connection();
        *self.flow()? = Flow::Waiting(pending);
        Ok(connection)
    }

    fn disconnect(&self) -> Result<(), StorageError> {
        *self.flow()? = Flow::Idle;
        *self.access()? = None;
        self.layout_ready.store(false, Ordering::Release);
        if let Some(file) = TokenFile::read(&self.token_path) {
            token::revoke(&self.agent, &self.endpoints, &file.refresh_token)?;
        }
        self.forget_token()
    }

    fn status(&self) -> Result<Connection, StorageError> {
        let mut flow = self.flow()?;
        let (next, connection) = match &mut *flow {
            Flow::Idle => return self.stored(),
            Flow::Expired => return Ok(Connection::CodeExpired),
            Flow::Waiting(pending) => self.advance(pending)?,
        };
        if let Some(next) = next {
            *flow = next;
        }
        Ok(connection)
    }

    fn create(
        &self,
        space: &Space,
        key: &Key,
        bytes: &[u8],
        meta: &Meta,
    ) -> Result<Object, StorageError> {
        self.with_drive(|drive| drive.create(space, key, bytes, meta))
    }

    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        self.with_drive(|drive| drive.list(space, prefix))
    }

    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        self.with_drive(|drive| drive.get(space, key))
    }

    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        self.with_drive(|drive| drive.stat(space, key))
    }

    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        self.with_drive(|drive| drive.delete(space, key))
    }
}

#[cfg(test)]
mod tests;
