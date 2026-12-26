//! The first sealing (ADR-0109 D6): each secret of a store is sealed with the value it has, then
//! the one-time steps run. It can stop at any point: each secret is then plain or sealed, and
//! the next start does what the record does not name.

use std::path::Path;

use super::error::{Reason, SealedError, StoreKeyError};
use super::lock::StoreLock;
use super::mechanism::{self, Mechanism};
use super::record::{self, Record};
use super::secret::{self, Secret};
use super::{blob, leftover, ProtectionLevel};

/// What one run of the first sealing left.
#[derive(Debug)]
pub struct FirstSealing {
    /// The protection level of the store, or why its store key cannot be used. With an error,
    /// this run changed no secret and ran no step.
    pub level: Result<ProtectionLevel, StoreKeyError>,
    /// The secrets that do not open, and why: each keeps its kind from being sealed for good.
    pub closed: Vec<SealedError>,
    /// What this run could not write, list or delete, and each one-time step that did not end.
    pub undone: Vec<anyhow::Error>,
}

/// What the first sealing uses outside the store; a test gives its own.
pub(super) struct Host<'a> {
    pub(super) mechanisms: &'a [Mechanism],
    pub(super) delete_old_telegram_config: &'a dyn Fn(&Path) -> anyhow::Result<()>,
}

impl Host<'_> {
    pub(super) fn this() -> Host<'static> {
        Host {
            mechanisms: mechanism::ORDER,
            delete_old_telegram_config: &crate::telegram_state::legacy::delete_legacy_config,
        }
    }
}

/// A step that runs once per store.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// Delete the Telegram config that an older version left outside the store, in clear.
    OldTelegramConfig,
    /// End the relay grants this daemon made: a copy of the store of a peer can hold them.
    IssuedGrants,
}

impl Step {
    const ALL: [Step; 2] = [Step::OldTelegramConfig, Step::IssuedGrants];

    /// The word of this step in the record. It is on disk: it never changes.
    fn word(self) -> &'static str {
        match self {
            Step::OldTelegramConfig => "old-telegram-config",
            Step::IssuedGrants => "issued-grants",
        }
    }

    fn run(self, store: &Path, host: &Host<'_>) -> anyhow::Result<()> {
        match self {
            Step::OldTelegramConfig => (host.delete_old_telegram_config)(store),
            Step::IssuedGrants => crate::vault::end_every_checkout(store),
        }
    }
}

/// Seals each secret of `store` and runs each one-time step that its record does not name.
/// `reached` is called after each write: a test stops there.
pub(super) fn run(store: &Path, host: &Host<'_>, reached: &mut dyn FnMut()) -> FirstSealing {
    let mut left = Left::default();
    let level = seal_store(store, host, reached, &mut left);
    FirstSealing {
        level,
        closed: left.closed,
        undone: left.undone,
    }
}

fn seal_store(
    store: &Path,
    host: &Host<'_>,
    reached: &mut dyn FnMut(),
    left: &mut Left,
) -> Result<ProtectionLevel, StoreKeyError> {
    let lock = StoreLock::take(store).map_err(StoreKeyError::Write)?;
    left.undone.extend(leftover::sweep(&lock));
    let key = super::open_or_make_store_key(&lock, host.mechanisms)?;
    let record = record::read(store).map_err(StoreKeyError::Record)?;
    reached();
    let mut sealing = Sealing {
        lock,
        record,
        reached,
        left,
    };
    sealing.seal_kinds();
    sealing.run_steps(host);
    Ok(key.mechanism().level())
}

/// What a run leaves for the next start.
#[derive(Default)]
struct Left {
    closed: Vec<SealedError>,
    undone: Vec<anyhow::Error>,
}

/// Why the file of a secret is not sealed yet.
enum NotSealed {
    /// It does not open.
    Closed(Reason),
    /// It opens, and its sealed file could not be written.
    Unwritten(Reason),
}

/// A run that holds the lock of its store to the end, so a second daemon waits, then finds the
/// work done.
struct Sealing<'a> {
    lock: StoreLock<'a>,
    record: Record,
    reached: &'a mut dyn FnMut(),
    left: &'a mut Left,
}

impl Sealing<'_> {
    /// Seals each kind that the record does not name; a kind with a failure waits for the next
    /// start, and stops no other kind.
    fn seal_kinds(&mut self) {
        for secret in secret::ONE_PER_STORE {
            self.seal_kind(secret.kind(), std::slice::from_ref(&secret));
        }
        let kind = Secret::VaultIdentity { id: String::new() }.kind();
        match secret::vault_identities(self.lock.store()) {
            Ok(identities) => self.seal_kind(kind, &identities),
            Err(e) => self.left.undone.push(anyhow::Error::msg(e)),
        }
    }

    /// Seals `secrets`, all of `kind`, then records the kind. The record comes last: from there
    /// on, a plain file of the kind is refused.
    fn seal_kind(&mut self, kind: &str, secrets: &[Secret]) {
        if self.record.names(kind) {
            return;
        }
        let mut whole = true;
        for secret in secrets {
            whole &= self.seal_secret(secret);
        }
        if !whole {
            return;
        }
        if let Err(e) = self.keep(self.record.with_sealed(kind)) {
            let error = anyhow::anyhow!("recording that the {kind} is sealed: {e}");
            self.left.undone.push(error);
        }
    }

    /// Whether the file of `secret` is sealed now; a failure is kept for the caller of the run.
    fn seal_secret(&mut self, secret: &Secret) -> bool {
        match self.seal_file(secret) {
            Ok(()) => return true,
            Err(NotSealed::Closed(reason)) => {
                self.left.closed.push(SealedError::new(secret, reason));
            }
            Err(NotSealed::Unwritten(reason)) => {
                let error = anyhow::anyhow!("sealing the {secret}: {reason}");
                self.left.undone.push(error);
            }
        }
        false
    }

    /// Seals the file of `secret` with the value it has. A file that is sealed already is only
    /// opened, and one that does not open is left as it is.
    fn seal_file(&mut self, secret: &Secret) -> Result<(), NotSealed> {
        let path = secret.path_in(self.lock.store());
        let Some(value) = super::open(&path, secret).map_err(NotSealed::Closed)? else {
            return Ok(());
        };
        if is_sealed_at(&path)? {
            return Ok(());
        }
        super::write(&self.lock, &path, secret, &value).map_err(NotSealed::Unwritten)?;
        (self.reached)();
        let kept = super::open(&path, secret).map_err(NotSealed::Closed)?;
        if is_sealed_at(&path)? && kept.is_some_and(|kept| kept == value) {
            Ok(())
        } else {
            Err(NotSealed::Closed(Reason::Damaged))
        }
    }

    fn run_steps(&mut self, host: &Host<'_>) {
        for step in Step::ALL {
            if let Err(e) = self.run_step(step, host) {
                self.left.undone.push(e);
            }
        }
    }

    fn run_step(&mut self, step: Step, host: &Host<'_>) -> anyhow::Result<()> {
        if self.record.is_done(step.word()) {
            return Ok(());
        }
        step.run(self.lock.store(), host)?;
        (self.reached)();
        self.keep(self.record.with_done(step.word()))
            .map_err(anyhow::Error::msg)
    }

    /// Writes `record`, which is the record of this run once it is on disk.
    fn keep(&mut self, record: Record) -> Result<(), String> {
        record.write(&self.lock)?;
        self.record = record;
        (self.reached)();
        Ok(())
    }
}

fn is_sealed_at(path: &Path) -> Result<bool, NotSealed> {
    let file = super::read_if_present(path).map_err(|e| NotSealed::Closed(Reason::Read(e)))?;
    Ok(file.is_some_and(|file| blob::is_sealed(&file)))
}

#[cfg(test)]
mod tests;
