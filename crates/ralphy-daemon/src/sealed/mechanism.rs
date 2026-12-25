//! The ways to protect the store key (ADR-0109 D4). The one that made a key also opens it.

mod bound;
mod child;
#[cfg(windows)]
mod dpapi;
mod systemd;

use zeroize::Zeroizing;

use super::ProtectionLevel;

/// How a store key is protected. Its word is in the header of the store key file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mechanism {
    /// DPAPI of the Windows account.
    Dpapi,
    /// `systemd-creds --user` on a computer with no TPM: the key of the host.
    Systemd,
    /// `systemd-creds --user` on a computer with a TPM.
    SystemdTpm,
    /// A key made from values of this machine, which are in its system files.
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

/// The mechanisms of this platform, the strongest first.
#[cfg(windows)]
pub(super) const ORDER: &[Mechanism] = &[Mechanism::Dpapi];
/// The mechanisms of this platform, the strongest first.
#[cfg(target_os = "linux")]
pub(super) const ORDER: &[Mechanism] = &[
    Mechanism::SystemdTpm,
    Mechanism::Systemd,
    Mechanism::Machine,
];
/// The mechanisms of this platform, the strongest first.
#[cfg(not(any(windows, target_os = "linux")))]
pub(super) const ORDER: &[Mechanism] = &[];

/// Every mechanism that a header can name.
const KNOWN: &[Mechanism] = &[
    Mechanism::Dpapi,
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

    /// The mechanisms of `order` that come before this one; `None` for one that is kept for good
    /// (ADR-0109 D4a).
    pub(super) fn stronger(self, order: &[Mechanism]) -> Option<&[Mechanism]> {
        match self {
            Mechanism::Machine | Mechanism::OwnerOnly => order.split(|one| *one == self).next(),
            Mechanism::Dpapi | Mechanism::Systemd | Mechanism::SystemdTpm => None,
            #[cfg(test)]
            Mechanism::Unopenable | Mechanism::Fake => None,
        }
    }

    pub(super) fn level(self) -> ProtectionLevel {
        match self {
            Mechanism::Dpapi | Mechanism::SystemdTpm => ProtectionLevel::System,
            Mechanism::Systemd | Mechanism::Machine => ProtectionLevel::ThisMachine,
            Mechanism::OwnerOnly => ProtectionLevel::OwnerOnly,
            #[cfg(test)]
            Mechanism::Unopenable | Mechanism::Fake => ProtectionLevel::System,
        }
    }

    fn protect(self, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        match self {
            Mechanism::Dpapi => dpapi::protect(plain),
            Mechanism::Systemd => systemd::protect(plain),
            Mechanism::SystemdTpm => systemd::protect_with_tpm(plain),
            Mechanism::Machine => bound::protect(plain),
            Mechanism::OwnerOnly => Ok(Zeroizing::new(plain.to_vec())),
            #[cfg(test)]
            Mechanism::Unopenable => Ok(Zeroizing::new(plain.to_vec())),
            #[cfg(test)]
            Mechanism::Fake => Ok(Zeroizing::new([b"fake:", plain].concat())),
        }
    }

    pub(super) fn unprotect(self, protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        match self {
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
        }
    }
}

/// `plain` under the first of `mechanisms` that protects it and opens it again; `None` when
/// none does.
pub(super) fn protect_with_first(
    mechanisms: &[Mechanism],
    plain: &[u8],
) -> Option<(Mechanism, Zeroizing<Vec<u8>>)> {
    for &mechanism in mechanisms {
        match protect_and_check(mechanism, plain) {
            Ok(protected) => return Some((mechanism, protected)),
            Err(reason) => {
                let word = mechanism.word();
                tracing::warn!("the way \"{word}\" cannot protect the store key: {reason}");
            }
        }
    }
    None
}

fn protect_and_check(mechanism: Mechanism, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let protected = mechanism.protect(plain)?;
    if mechanism.unprotect(&protected)?.as_slice() == plain {
        Ok(protected)
    } else {
        Err("it opens to other bytes".to_owned())
    }
}

/// A store key that DPAPI protects, read on another system.
#[cfg(not(windows))]
mod dpapi {
    use zeroize::Zeroizing;

    const REFUSED: &str = "only the Windows account that made it opens it";

    pub(super) fn protect(_plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Err(REFUSED.to_owned())
    }

    pub(super) fn unprotect(_protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Err(REFUSED.to_owned())
    }
}
