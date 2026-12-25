//! The machine binding (ADR-0109 D4 item 5): the store key is encrypted with a key made from
//! three values that a copy of the store does not hold. They are in the system files of the
//! machine, and are not secret there.

#[cfg(any(target_os = "linux", test))]
mod linux;

use std::time::Duration;

use hkdf::Hkdf;
use sha2_for_hkdf::Sha256;
use zeroize::Zeroizing;

use crate::sealed::blob::{self, Label};
use crate::sealed::store_key::{KeyId, KEY_LEN};

/// The files with the mounts of this process, and with the kernel line that started the system.
const STARTED: [&str; 2] = ["/proc/self/mountinfo", "/proc/cmdline"];
#[cfg(not(target_os = "linux"))]
const NOT_LINUX: &str = "only the Linux system that made it opens it";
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

/// The values that tie a store key to one account on one machine.
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Machine {
    /// What `/etc/machine-id` holds.
    id: String,
    root_uuid: String,
    uid: u32,
}

impl Machine {
    /// The machine whose `/etc/machine-id` holds `machine_id` and whose root file system has the
    /// UUID `root_uuid`, both as the system writes them, with a line end.
    #[cfg(any(target_os = "linux", test))]
    fn new(machine_id: &str, root_uuid: &str, uid: u32) -> Result<Machine, String> {
        let (machine_id, root_uuid) = (machine_id.trim_ascii_end(), root_uuid.trim_ascii_end());
        let is_hex = |b: u8| b.is_ascii_hexdigit();
        if machine_id.len() != 32 || !machine_id.bytes().all(is_hex) {
            return Err("this system has no machine id in /etc/machine-id".to_owned());
        }
        let is_uuid = !root_uuid.is_empty() && root_uuid.bytes().all(|b| is_hex(b) || b == b'-');
        if !is_uuid {
            return Err("the root file system has no UUID".to_owned());
        }
        Ok(Machine {
            id: machine_id.to_owned(),
            root_uuid: root_uuid.to_owned(),
            uid,
        })
    }

    #[cfg(target_os = "linux")]
    fn this(limit: Duration) -> Result<Machine, String> {
        linux::this_machine(limit)
    }

    /// Whether this machine has the same values at its next start, by files such as [`STARTED`].
    #[cfg(target_os = "linux")]
    fn stays(started: [&str; 2]) -> Result<(), String> {
        linux::machine_stays(started)
    }

    #[cfg(not(target_os = "linux"))]
    fn stays(_started: [&str; 2]) -> Result<(), String> {
        Err(NOT_LINUX.to_owned())
    }

    #[cfg(not(target_os = "linux"))]
    fn this(_limit: Duration) -> Result<Machine, String> {
        Err(NOT_LINUX.to_owned())
    }

    /// The key that encrypts the store key: HKDF-SHA256 over the three values.
    fn key(&self, salt: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
        let values = Zeroizing::new(blob::with_lengths(&[
            self.id.as_bytes(),
            self.root_uuid.as_bytes(),
            &self.uid.to_le_bytes(),
        ]));
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        Hkdf::<Sha256>::new(Some(salt), &values)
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
    Machine::this(TO_OPEN)?.unprotect(protected)
}

#[cfg(test)]
mod tests;
