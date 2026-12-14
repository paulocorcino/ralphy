//! The Google Drive storage provider (ADR-0103): the cloud storage port over the OAuth
//! device flow and the Drive API v3. The refresh token is a secret Ralphy owns (ADR-0072
//! D7): it is written owner-only through the writer the composition root gives.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use ralphy_cloud_storage::{CloudStorage, Connection, Key, Meta, Object, Space, StorageError};

mod device;
mod http;
mod token;

use device::{Pending, Poll};
use token::TokenFile;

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
        let id = option_env!("RALPHY_GDRIVE_CLIENT_ID")?;
        let secret = option_env!("RALPHY_GDRIVE_CLIENT_SECRET")?;
        Some(Self::new(id, secret))
    }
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
            token::refresh(&self.agent, &self.endpoints, &self.client, &mut file)?;
            file.save(&self.token_path, self.write_secret)?;
        }
        Ok(Connection::Connected {
            account: file.account,
        })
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

fn not_built<T>() -> Result<T, StorageError> {
    Err(StorageError::Refused("not built yet".to_owned()))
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

    fn create(&self, _: &Space, _: &Key, _: &[u8], _: &Meta) -> Result<Object, StorageError> {
        not_built()
    }

    fn list(&self, _: &Space, _: &str) -> Result<Vec<Object>, StorageError> {
        not_built()
    }

    fn get(&self, _: &Space, _: &Key) -> Result<Vec<u8>, StorageError> {
        not_built()
    }

    fn stat(&self, _: &Space, _: &Key) -> Result<Option<Object>, StorageError> {
        not_built()
    }

    fn delete(&self, _: &Space, _: &Key) -> Result<(), StorageError> {
        not_built()
    }
}

#[cfg(test)]
mod tests;
