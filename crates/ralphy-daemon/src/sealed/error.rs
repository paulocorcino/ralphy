//! Why a secret or the store key cannot be used (ADR-0109 D5). No text here holds bytes of a
//! secret or of its file.

use std::borrow::Cow;

use super::secret::Secret;

/// A secret that cannot be used, and why. An absent file is not an error.
#[derive(Debug, thiserror::Error)]
#[error("the {secret} cannot be used: {reason}")]
pub struct SealedError {
    pub secret: Secret,
    pub reason: Reason,
}

impl SealedError {
    /// Whether the secret only waits for Windows (ADR-0109, amendment of 2026-12-31).
    pub(crate) fn waits_for_windows(&self) -> bool {
        self.reason.can_pass()
    }

    pub(super) fn new(secret: &Secret, reason: Reason) -> SealedError {
        SealedError {
            secret: secret.clone(),
            reason,
        }
    }
}

impl Reason {
    /// Whether the secret can open later with no repair, as [`StoreKeyError::can_pass`] says.
    fn can_pass(&self) -> bool {
        matches!(self, Reason::StoreKey(e) | Reason::NextStoreKey(e) if e.can_pass())
    }
}

/// Why one secret cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum Reason {
    #[error(transparent)]
    StoreKey(#[from] StoreKeyError),
    #[error("it was sealed with another store key")]
    OtherStoreKey,
    /// It was sealed with the key of a move up that did not end, and that key does not open.
    #[error("its store key, in the file store-key.next, does not open: {0}")]
    NextStoreKey(StoreKeyError),
    #[error("its file is damaged, or it is the file of another secret")]
    Damaged,
    #[error("its file has a format that this version of Ralphy does not know")]
    UnknownFormat,
    #[error("its file is not sealed, and this store accepts only sealed files")]
    Plain,
    #[error("it has no value")]
    Empty,
    #[error("the file {0} holds a value of it in clear, and only its own file is accepted")]
    LeftInSettings(Cow<'static, str>),
    #[error("{0}")]
    Settings(String),
    #[error("the record of the first sealing cannot be used: {0}")]
    Record(RecordError),
    #[error("{0}")]
    Read(String),
    #[error("{0}")]
    Write(String),
}

/// Why the store key cannot be used.
#[derive(Debug, Clone, thiserror::Error)]
pub enum StoreKeyError {
    #[error("the store key is missing")]
    Missing,
    #[error("the store key is damaged, or a newer version of Ralphy wrote it")]
    Damaged,
    #[error("the system does not open the store key: {0}")]
    Mechanism(String),
    /// A store in WSL: only the Ralphy binary for Windows opens its store key.
    #[error("the Windows account does not open the store key: {0}")]
    WindowsAccount(WindowsAccountError),
    #[error("the record of the first sealing cannot be used: {0}")]
    Record(RecordError),
    #[error("{0}")]
    Read(String),
    #[error("{0}")]
    Write(String),
}

impl StoreKeyError {
    /// Whether the same question can get another answer later: Windows did not start its Ralphy,
    /// or gave no answer. Any other failure stays until somebody repairs it.
    pub(super) fn can_pass(&self) -> bool {
        matches!(
            self,
            StoreKeyError::WindowsAccount(
                WindowsAccountError::NotStarted(_) | WindowsAccountError::NoAnswer(_)
            )
        )
    }
}

/// What the Ralphy binary for Windows did in place of giving the bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WindowsAccountError {
    #[error("Ralphy on Windows did not start: {0}")]
    NotStarted(String),
    #[error("Ralphy on Windows gave no answer that this Ralphy knows: {0}")]
    NoAnswer(String),
    #[error("Ralphy on Windows refused: {0}")]
    Refused(String),
}

/// Why the record of the first sealing does not read.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{why}")]
pub struct RecordError {
    pub why: String,
    /// The store has no store key either: a new one opens no secret that the old one sealed.
    pub store_key_absent: bool,
}
