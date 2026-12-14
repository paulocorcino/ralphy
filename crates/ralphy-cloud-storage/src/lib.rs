//! The cloud storage port: the verbs every storage provider implements (ADR-0103).
//! The port has no overwrite and no conditional write (ADR-0103 D3).

use std::fmt::Debug;

pub mod contract;
mod key;
mod memory;

pub use key::{Key, Meta, Space};
pub use memory::InMemory;

/// The state of the link between the daemon and a storage provider account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Disconnected,
    /// The operator must enter `user_code` at `verify_url` before `expires_at`.
    Waiting {
        user_code: String,
        verify_url: String,
        expires_at: jiff::Timestamp,
    },
    CodeExpired,
    Connected {
        account: String,
    },
}

/// One stored object of a cloud space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub key: Key,
    pub size: u64,
    pub created: jiff::Timestamp,
    pub meta: Meta,
}

/// Why a storage call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StorageError {
    #[error("the cloud storage is not connected")]
    NotConnected,
    #[error("the cloud storage is full")]
    QuotaFull,
    #[error("the object does not exist")]
    NotFound,
    #[error("refused: {0}")]
    Refused(String),
    #[error("the storage provider cannot be reached: {0}")]
    Unreachable(String),
    #[error("the storage provider gave an answer Ralphy cannot read: {0}")]
    BadAnswer(String),
}

/// The port a storage provider adapter implements. Every call blocks.
pub trait CloudStorage: Send + Sync + Debug {
    fn connect(&self) -> Result<Connection, StorageError>;
    fn disconnect(&self) -> Result<(), StorageError>;
    fn status(&self) -> Result<Connection, StorageError>;
    /// Writes a new object; a key that exists is `Refused`.
    fn create(
        &self,
        space: &Space,
        key: &Key,
        bytes: &[u8],
        meta: &Meta,
    ) -> Result<Object, StorageError>;
    /// The objects whose key starts with `prefix`, sorted by key.
    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError>;
    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError>;
    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError>;
    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError>;
}

#[cfg(test)]
mod tests;
