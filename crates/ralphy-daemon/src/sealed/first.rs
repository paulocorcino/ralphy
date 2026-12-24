//! The first sealing (ADR-0109 D6): each secret of a store is sealed with the value it has, then
//! the one-time steps run. It can stop at any point: each secret is then plain or sealed, and
//! the next start does what the record does not name.

use std::path::Path;

use super::error::{Reason, SealedError, StoreKeyError};
use super::lock::StoreLock;
use super::mechanism::{self, Mechanism};
use super::record::{self, Record};
use super::secret::{self, Secret};
use super::{blob, ProtectionLevel};

/// What one run of the first sealing left.
#[derive(Debug)]
pub struct FirstSealing {
    /// The protection level of the store, or why its store key cannot be used. With an error,
    /// this run changed no secret and ran no step.
    pub level: Result<ProtectionLevel, StoreKeyError>,
    /// The secrets that keep their kind from being sealed for good, and why.
    pub closed: Vec<SealedError>,
    /// Why a one-time step did not end.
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
    let (level, closed, undone) = match Sealing::begin(store, host.mechanisms, reached) {
        Ok((level, mut sealing)) => (Ok(level), sealing.seal_kinds(), sealing.run_steps(host)),
        Err(e) => (Err(e), Vec::new(), Vec::new()),
    };
    FirstSealing {
        level,
        closed,
        undone,
    }
}

/// A run that holds the lock of its store to the end, so a second daemon waits, then finds the
/// work done.
struct Sealing<'a> {
    lock: StoreLock<'a>,
    record: Record,
    reached: &'a mut dyn FnMut(),
}

impl<'a> Sealing<'a> {
    fn begin(
        store: &'a Path,
        mechanisms: &[Mechanism],
        reached: &'a mut dyn FnMut(),
    ) -> Result<(ProtectionLevel, Sealing<'a>), StoreKeyError> {
        let lock = StoreLock::take(store).map_err(StoreKeyError::Write)?;
        let key = super::open_or_make_store_key(&lock, mechanisms)?;
        let record = record::read(store).map_err(StoreKeyError::Record)?;
        reached();
        let sealing = Sealing {
            lock,
            record,
            reached,
        };
        Ok((key.mechanism().level(), sealing))
    }

    /// Seals each kind that the record does not name; a kind with a failure waits for the next
    /// start, and stops no other kind.
    fn seal_kinds(&mut self) -> Vec<SealedError> {
        let mut closed = Vec::new();
        for secret in secret::ONE_PER_STORE {
            closed.extend(self.seal_kind(&secret, Ok(vec![secret.clone()])));
        }
        let any_identity = Secret::VaultIdentity { id: String::new() };
        let identities = secret::vault_identities(self.lock.store());
        closed.extend(self.seal_kind(&any_identity, identities));
        closed
    }

    /// Seals `secrets`, all of the kind of `named`, then records the kind. The record comes
    /// last: from there on, a plain file of the kind is refused.
    fn seal_kind(
        &mut self,
        named: &Secret,
        secrets: Result<Vec<Secret>, String>,
    ) -> Vec<SealedError> {
        if self.record.names(named.kind()) {
            return Vec::new();
        }
        let secrets = match secrets {
            Ok(secrets) => secrets,
            Err(e) => return vec![SealedError::new(named, Reason::Read(e))],
        };
        let mut closed = Vec::new();
        for secret in &secrets {
            if let Err(reason) = self.seal_file(secret) {
                closed.push(SealedError::new(secret, reason));
            }
        }
        if closed.is_empty() {
            if let Err(e) = self.keep(self.record.with_sealed(named.kind())) {
                closed.push(SealedError::new(named, Reason::Write(e)));
            }
        }
        closed
    }

    /// Seals the file of `secret` with the value it has. A file that is sealed already is only
    /// opened, and one that does not open is left as it is.
    fn seal_file(&mut self, secret: &Secret) -> Result<(), Reason> {
        let path = secret.path_in(self.lock.store());
        let Some(value) = super::open(&path, secret)? else {
            return Ok(());
        };
        if is_sealed_at(&path)? {
            return Ok(());
        }
        super::write(&self.lock, &path, secret, &value)?;
        (self.reached)();
        let kept = super::open(&path, secret)?;
        if is_sealed_at(&path)? && kept.is_some_and(|kept| kept == value) {
            Ok(())
        } else {
            Err(Reason::Damaged)
        }
    }

    fn run_steps(&mut self, host: &Host<'_>) -> Vec<anyhow::Error> {
        let mut undone = Vec::new();
        for step in Step::ALL {
            if let Err(e) = self.run_step(step, host) {
                undone.push(e);
            }
        }
        undone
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

fn is_sealed_at(path: &Path) -> Result<bool, Reason> {
    let file = super::read_if_present(path).map_err(Reason::Read)?;
    Ok(file.is_some_and(|file| blob::is_sealed(&file)))
}

#[cfg(test)]
mod tests;
