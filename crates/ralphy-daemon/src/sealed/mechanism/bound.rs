//! The machine binding (ADR-0109 D4 items 2 and 5): the store key is encrypted with a key made
//! from values that a copy of the store does not hold. They are in other files of the machine,
//! and are not secret there.

#[cfg(test)]
pub(super) mod fake;
#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;

use std::time::Duration;

use hkdf::Hkdf;
use sha2_for_hkdf::Sha256;
use zeroize::Zeroizing;

use crate::sealed::blob::{self, Label};
use crate::sealed::store_key::{KeyId, KEY_LEN};

/// The files with the mounts of this process, and with the kernel line that started the system.
const STARTED: [&str; 2] = ["/proc/self/mountinfo", "/proc/cmdline"];
const SALT_LEN: usize = 32;
/// The time to read the machine when a binding is made: the start of the daemon waits for it,
/// and has another way.
const TO_MAKE: Duration = Duration::from_secs(3);
/// The time when one is opened: a start with a busy disk still opens its store.
const TO_OPEN: Duration = Duration::from_secs(10);

/// Names the use of the made key. Every bound store key on disk depends on it: it never changes.
const INFO: &[u8] = b"ralphy store key 1";

/// What the encrypted store key is bound to. The made key has no name of its own.
const LABEL: Label<'static> = Label {
    key_id: [0; size_of::<KeyId>()],
    kind: "store-key",
    id: "",
};

/// The values that tie a store key to one account on one machine, each with its length before it.
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Machine(Vec<u8>);

impl Machine {
    /// Every bound store key on disk depends on the values and on their order.
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    fn of(values: &[&[u8]]) -> Machine {
        Machine(blob::with_lengths(values))
    }

    #[cfg(target_os = "linux")]
    fn this(limit: Duration) -> Result<Machine, String> {
        linux::this_machine(limit)
    }

    #[cfg(target_os = "macos")]
    fn this(limit: Duration) -> Result<Machine, String> {
        macos::this_machine(limit)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn this(_limit: Duration) -> Result<Machine, String> {
        Err("only the Linux or macOS computer that made it opens it".to_owned())
    }

    /// Whether this machine has the same values at its next start, by files such as [`STARTED`].
    #[cfg(target_os = "linux")]
    fn stays(started: [&str; 2]) -> Result<(), String> {
        linux::machine_stays(started)
    }

    #[cfg(not(target_os = "linux"))]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "one signature across systems: only Linux has a value that can change"
    )]
    fn stays(_started: [&str; 2]) -> Result<(), String> {
        Ok(())
    }

    /// The key that encrypts the store key: HKDF-SHA256 over the values.
    fn key(&self, salt: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        Hkdf::<Sha256>::new(Some(salt), &self.0)
            .expand(INFO, key.as_mut_slice())
            .map_err(|e| format!("making a key from this machine: {e}"))?;
        Ok(key)
    }

    /// `plain`, encrypted for this machine: the salt, then a sealed file.
    fn protect(&self, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let mut salt = [0u8; SALT_LEN];
        crate::sealed::fill_random(&mut salt)?;
        let sealed = blob::seal_as(&*self.key(&salt)?, &LABEL, plain)?;
        Ok(Zeroizing::new([salt.as_slice(), &sealed].concat()))
    }

    fn unprotect(&self, protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let (salt, sealed) = protected
            .split_at_checked(SALT_LEN)
            .ok_or("its file is damaged")?;
        match blob::open_as(&*self.key(salt)?, &LABEL, sealed) {
            Ok(plain) => Ok(plain),
            // The reasons of a sealed secret name another store key, which says nothing here.
            Err(_) => Err(
                "it was made on another computer or by another account, or its file is damaged"
                    .to_owned(),
            ),
        }
    }
}

/// Refuses a machine that can have other values at its next start: nothing would open the
/// binding then.
pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    #[cfg(test)]
    if let Some(machine) = fake::current() {
        return machine.protect(plain);
    }
    protect_by(STARTED, plain)
}

/// Refuses a machine whose machine id can be another one at its next start.
pub(super) fn machine_stays() -> Result<(), String> {
    Machine::stays(STARTED)
}

/// [`protect`], with other files that say how this system started.
fn protect_by(started: [&str; 2], plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    Machine::stays(started)?;
    Machine::this(TO_MAKE)?.protect(plain)
}

pub(super) fn unprotect(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    #[cfg(test)]
    if let Some(machine) = fake::current() {
        return machine.unprotect(protected);
    }
    Machine::this(TO_OPEN)?.unprotect(protected)
}

#[cfg(test)]
mod tests;
