//! The ways to protect the store key (ADR-0109 D4). The one that made a key also opens it.

mod bound;
mod child;
#[cfg(windows)]
mod dpapi;
mod protocol;
mod systemd;
mod temporary;
pub(in crate::sealed) mod windows_binary;

use std::path::Path;

use zeroize::Zeroizing;

use super::error::StoreKeyError;
use super::ProtectionLevel;
pub(super) use windows_binary::{answer_one, keep_folder, write_path_file, COMMAND as SEAL_BYTES};

/// How a store key is protected. Its word is in the header of the store key file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mechanism {
    /// DPAPI of the Windows account.
    Dpapi,
    /// The Windows account, asked from WSL through the Ralphy binary for Windows.
    WindowsAccount,
    /// `systemd-creds --user`, with the key of the host alone.
    Systemd,
    /// `systemd-creds --user`, with the key of the host and a TPM. No order names it: only the
    /// credential that the program made says that a TPM took part.
    SystemdTpm,
    /// A key made from values of this machine, which are in other files of it too.
    Machine,
    /// No protection beyond the owner-only file.
    OwnerOnly,
    /// One that protects a key and never opens it again.
    #[cfg(test)]
    Unopenable,
    /// A system mechanism that works on every platform.
    #[cfg(test)]
    Fake,
}

/// The mechanisms of this platform for the store key of `store`, the strongest first.
pub(super) fn order_for(store: &Path) -> &'static [Mechanism] {
    order_on(std::env::consts::OS, store)
}

/// [`order_for`] on the system `os`, as `std::env::consts::OS` names it. Each call of
/// `systemd-creds` starts a service of the system: a store that does not last asks for none.
fn order_on(os: &str, store: &Path) -> &'static [Mechanism] {
    match os {
        "windows" => &[Mechanism::Dpapi],
        "linux" if temporary::holds(store) => {
            tracing::info!(
                "the store is in a folder for temporary files, so its store key is tied to this \
                 computer and systemd-creds is not asked"
            );
            &[Mechanism::Machine]
        }
        "linux" if windows_binary::is_offered(store) => &[
            Mechanism::WindowsAccount,
            Mechanism::Systemd,
            Mechanism::Machine,
        ],
        "linux" => &[Mechanism::Systemd, Mechanism::Machine],
        "macos" => &[Mechanism::Machine],
        _ => &[],
    }
}

/// Every mechanism that a header can name.
const KNOWN: &[Mechanism] = &[
    Mechanism::Dpapi,
    Mechanism::WindowsAccount,
    Mechanism::Systemd,
    Mechanism::SystemdTpm,
    Mechanism::Machine,
    Mechanism::OwnerOnly,
    #[cfg(test)]
    Mechanism::Fake,
];

impl Mechanism {
    /// The word in the header. It is on disk: it never changes.
    pub(super) fn word(self) -> &'static str {
        match self {
            Mechanism::Dpapi => "dpapi",
            Mechanism::WindowsAccount => "windows-account",
            Mechanism::Systemd => "systemd-creds",
            Mechanism::SystemdTpm => "systemd-creds-tpm",
            Mechanism::Machine => "machine",
            Mechanism::OwnerOnly => "owner-only",
            #[cfg(test)]
            Mechanism::Unopenable => "unopenable",
            #[cfg(test)]
            Mechanism::Fake => "fake",
        }
    }

    pub(super) fn from_word(word: &[u8]) -> Option<Mechanism> {
        let mut known = KNOWN.iter().copied();
        known.find(|mechanism| mechanism.word().as_bytes() == word)
    }

    /// The mechanisms of `order` that replace this one; `None` for one that is kept for good
    /// (ADR-0109 D4a). A stronger one that is not here now can have left a move that stopped.
    pub(super) fn stronger(self, order: &[Mechanism]) -> Option<&[Mechanism]> {
        match self {
            Mechanism::Machine | Mechanism::OwnerOnly => order.split(|one| *one == self).next(),
            // A copy of the WSL disk holds the key of the host. No other mechanism is stronger.
            Mechanism::Systemd => {
                let end = usize::from(order.first() == Some(&Mechanism::WindowsAccount));
                order.get(..end)
            }
            Mechanism::Dpapi | Mechanism::WindowsAccount | Mechanism::SystemdTpm => None,
            #[cfg(test)]
            Mechanism::Unopenable | Mechanism::Fake => None,
        }
    }

    pub(super) fn level(self) -> ProtectionLevel {
        match self {
            Mechanism::Dpapi | Mechanism::WindowsAccount | Mechanism::SystemdTpm => {
                ProtectionLevel::System
            }
            Mechanism::Systemd | Mechanism::Machine => ProtectionLevel::ThisMachine,
            Mechanism::OwnerOnly => ProtectionLevel::OwnerOnly,
            #[cfg(test)]
            Mechanism::Unopenable | Mechanism::Fake => ProtectionLevel::System,
        }
    }

    /// The mechanism that the header names for `protected`, which this one made.
    fn that_made(self, protected: &[u8]) -> Mechanism {
        if self == Mechanism::Systemd && systemd::used_a_tpm(protected) {
            Mechanism::SystemdTpm
        } else {
            self
        }
    }

    /// `plain`, protected for the store key of `store`.
    fn protect(self, store: &Path, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        match self {
            Mechanism::Dpapi => dpapi::protect(plain),
            Mechanism::WindowsAccount => {
                windows_binary::protect(store, plain).map_err(|e| e.to_string())
            }
            Mechanism::Systemd | Mechanism::SystemdTpm => systemd::protect(plain),
            Mechanism::Machine => bound::protect(plain),
            Mechanism::OwnerOnly => Ok(Zeroizing::new(plain.to_vec())),
            #[cfg(test)]
            Mechanism::Unopenable => Ok(Zeroizing::new(plain.to_vec())),
            #[cfg(test)]
            Mechanism::Fake => Ok(Zeroizing::new([b"fake:", plain].concat())),
        }
    }

    pub(super) fn unprotect(
        self,
        store: &Path,
        protected: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, StoreKeyError> {
        let opened = match self {
            Mechanism::WindowsAccount => {
                return windows_binary::unprotect(store, protected)
                    .map_err(StoreKeyError::WindowsAccount);
            }
            Mechanism::Dpapi => dpapi::unprotect(protected),
            Mechanism::Systemd | Mechanism::SystemdTpm => systemd::unprotect(protected),
            Mechanism::Machine => bound::unprotect(protected),
            Mechanism::OwnerOnly => Ok(Zeroizing::new(protected.to_vec())),
            #[cfg(test)]
            Mechanism::Unopenable => Err("it never opens".to_owned()),
            #[cfg(test)]
            Mechanism::Fake => match protected.strip_prefix(b"fake:") {
                Some(plain) => Ok(Zeroizing::new(plain.to_vec())),
                None => Err("the fake does not open".to_owned()),
            },
        };
        opened.map_err(StoreKeyError::Mechanism)
    }
}

/// `plain` under the first of `mechanisms` that protects it and opens it again; `None` when
/// none does. `in_use` is the mechanism of the store key that a stronger one replaces.
pub(super) fn protect_with_first(
    store: &Path,
    mechanisms: &[Mechanism],
    in_use: Option<Mechanism>,
    plain: &[u8],
) -> Option<(Mechanism, Zeroizing<Vec<u8>>)> {
    let mut refused = Vec::new();
    let mut found = None;
    for &mechanism in mechanisms {
        match protect_and_check(mechanism, store, plain) {
            Ok(protected) => {
                found = Some((mechanism.that_made(&protected), protected));
                break;
            }
            Err(reason) => refused.push(format!("{}: {reason}", mechanism.word())),
        }
    }
    say_refused(&refused.join("; "), in_use);
    found
}

/// One line for all the mechanisms that did not work. It is no alarm when the store key is
/// protected already: a host with no stronger mechanism says it at each start.
fn say_refused(refused: &str, in_use: Option<Mechanism>) {
    match in_use {
        _ if refused.is_empty() => {}
        Some(Mechanism::Machine | Mechanism::Systemd) => {
            tracing::info!("no stronger protection of the store key works here: {refused}");
        }
        _ => tracing::warn!("a protection of the store key does not work here: {refused}"),
    }
}

fn protect_and_check(
    mechanism: Mechanism,
    store: &Path,
    plain: &[u8],
) -> Result<Zeroizing<Vec<u8>>, String> {
    let protected = mechanism.protect(store, plain)?;
    let opened = mechanism
        .unprotect(store, &protected)
        .map_err(|e| e.to_string())?;
    if opened.as_slice() == plain {
        Ok(protected)
    } else {
        Err("it opens to other bytes".to_owned())
    }
}

/// A store key that DPAPI protects, read on another system.
#[cfg(not(windows))]
mod dpapi {
    use zeroize::Zeroizing;

    use super::protocol::Refusal;

    const REFUSED: &str = "only the Windows account that made it opens it";

    pub(super) fn protect(_plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Err(REFUSED.to_owned())
    }

    pub(super) fn unprotect(_protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Err(REFUSED.to_owned())
    }

    pub(super) fn protect_for_wsl(_plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
        Err(Refusal::System)
    }

    pub(super) fn open_for_wsl(_protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
        Err(Refusal::System)
    }
}

#[cfg(test)]
mod tests;
