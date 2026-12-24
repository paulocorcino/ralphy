//! The ways to protect the store key (ADR-0109 D4). The one that made a key also opens it.

#[cfg(windows)]
mod dpapi;

use zeroize::Zeroizing;

use super::ProtectionLevel;

/// How a store key is protected. Its word is in the header of the store key file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mechanism {
    /// DPAPI of the Windows account.
    Dpapi,
    /// No protection beyond the owner-only file.
    OwnerOnly,
    /// One that protects a key and never opens it again.
    #[cfg(test)]
    Unopenable,
}

/// The mechanisms of this platform, the strongest first.
#[cfg(windows)]
pub(super) const ORDER: &[Mechanism] = &[Mechanism::Dpapi];
/// The mechanisms of this platform, the strongest first.
#[cfg(not(windows))]
pub(super) const ORDER: &[Mechanism] = &[];

impl Mechanism {
    pub(super) fn word(self) -> &'static str {
        match self {
            Mechanism::Dpapi => "dpapi",
            Mechanism::OwnerOnly => "owner-only",
            #[cfg(test)]
            Mechanism::Unopenable => "unopenable",
        }
    }

    pub(super) fn from_word(word: &[u8]) -> Option<Mechanism> {
        [Mechanism::Dpapi, Mechanism::OwnerOnly]
            .into_iter()
            .find(|mechanism| mechanism.word().as_bytes() == word)
    }

    pub(super) fn level(self) -> ProtectionLevel {
        match self {
            Mechanism::Dpapi => ProtectionLevel::System,
            Mechanism::OwnerOnly => ProtectionLevel::OwnerOnly,
            #[cfg(test)]
            Mechanism::Unopenable => ProtectionLevel::System,
        }
    }

    fn protect(self, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        match self {
            Mechanism::Dpapi => dpapi::protect(plain),
            Mechanism::OwnerOnly => Ok(Zeroizing::new(plain.to_vec())),
            #[cfg(test)]
            Mechanism::Unopenable => Ok(Zeroizing::new(plain.to_vec())),
        }
    }

    pub(super) fn unprotect(self, protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        match self {
            Mechanism::Dpapi => dpapi::unprotect(protected),
            Mechanism::OwnerOnly => Ok(Zeroizing::new(protected.to_vec())),
            #[cfg(test)]
            Mechanism::Unopenable => Err("it never opens".to_owned()),
        }
    }
}

/// `plain` under the first of `mechanisms` that protects it and opens it again; owner-only
/// when none does.
pub(super) fn protect_with_first(
    mechanisms: &[Mechanism],
    plain: &[u8],
) -> (Mechanism, Zeroizing<Vec<u8>>) {
    for &mechanism in mechanisms {
        match protect_and_check(mechanism, plain) {
            Ok(protected) => return (mechanism, protected),
            Err(reason) => {
                let word = mechanism.word();
                tracing::warn!("{word} cannot protect the store key: {reason}");
            }
        }
    }
    (Mechanism::OwnerOnly, Zeroizing::new(plain.to_vec()))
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
