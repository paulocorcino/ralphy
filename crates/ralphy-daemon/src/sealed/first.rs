//! The first sealing (ADR-0109 D6): each secret of a store is sealed with the value it has, then
//! the one-time steps run. It can stop at any point: each secret is then plain or sealed, and
//! the next start does what the record does not name.

use std::path::Path;

use zeroize::Zeroizing;

use super::error::{Reason, SealedError, StoreKeyError};
use super::lock::StoreLock;
use super::mechanism::{self, Mechanism};
use super::record::{self, Record};
use super::secret::{self, Secret};
use super::settings::TokenInSettings;
use super::{blob, leftover, move_up, store_key, ProtectionLevel};
use crate::peer::key::{lock_for_work, AddPassphrase, KeyLock};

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
    /// The secrets that an older version kept in a settings file.
    pub(super) in_settings: &'a [TokenInSettings],
    /// Encrypts a copy of the peer key that an older version made.
    pub(super) add_passphrase: AddPassphrase<'a>,
}

impl<'a> Host<'a> {
    pub(super) fn this(store: &Path, in_settings: &'a [TokenInSettings]) -> Host<'a> {
        Host {
            in_settings,
            mechanisms: mechanism::order_for(store),
            delete_old_telegram_config: &crate::telegram_state::legacy::delete_legacy_config,
            add_passphrase: &crate::peer::key::add_passphrase,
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
    // Taken before the store lock, as `KeyLock` says, and held until the end.
    let peer_key = lock_for_work(store).unwrap_or_else(|e| {
        left.undone.push(e);
        None
    });
    let level = seal_store((store, peer_key.as_ref()), host, reached, &mut left);
    FirstSealing {
        level,
        closed: left.closed,
        undone: left.undone,
    }
}

fn seal_store(
    (store, peer_key): (&Path, Option<&KeyLock<'_>>),
    host: &Host<'_>,
    reached: &mut dyn FnMut(),
    left: &mut Left,
) -> Result<ProtectionLevel, StoreKeyError> {
    let lock = StoreLock::take(store).map_err(StoreKeyError::Write)?;
    left.undone.extend(leftover::sweep(&lock, host.in_settings));
    left.undone
        .extend(peer_key.into_iter().flat_map(|key| key.sweep(&lock)));
    let made_now = store_key::is_absent(store);
    let key = super::open_or_make_store_key(&lock, host.mechanisms)?;
    let mut record = record::read(store).map_err(StoreKeyError::Record)?;
    reached();
    let mut level = key.mechanism().level();
    // A new key has the best mechanism already.
    if !made_now {
        match move_up::run(&lock, (&key, &mut record), host.mechanisms, reached) {
            Ok(moved) => level = moved,
            Err(e) => left
                .undone
                .push(e.context("moving the secrets to a stronger store key")),
        }
    }
    let mut sealing = Sealing {
        lock,
        record,
        reached,
        left,
    };
    // The old config moves into the store first: its token is sealed with the others.
    let copied = sealing.run_step(Step::OldTelegramConfig, host);
    let old_config_waits = !copied && !crate::telegram_state::config_path_in(store).exists();
    sealing.seal_kinds(host.in_settings, old_config_waits);
    sealing.seal_peer_tokens();
    if let Some(peer_key) = peer_key {
        sealing.encrypt_peer_key(peer_key, host);
    }
    let kind = Secret::PeerKeyPassphrase {
        generation: String::new(),
    }
    .kind();
    sealing.seal_listed(kind, secret::peer_key_passphrases(store));
    sealing.run_step(Step::IssuedGrants, host);
    Ok(level)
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
    /// start, and stops no other kind. The Telegram token waits too while `old_config_waits`:
    /// a later copy of the old config would bring a plain token.
    fn seal_kinds(&mut self, in_settings: &[TokenInSettings], old_config_waits: bool) {
        for secret in secret::ONE_PER_STORE {
            let waits = secret == Secret::TelegramToken && old_config_waits;
            if !waits && self.move_out(&secret, in_settings) {
                self.seal_kind(secret.kind(), std::slice::from_ref(&secret));
            }
        }
        let kind = Secret::VaultIdentity { id: String::new() }.kind();
        self.seal_listed(kind, secret::vault_identities(self.lock.store()));
    }

    /// Seals the token of each peer that has one in its own file, after the descriptors that
    /// still hold one gave it. They are listed under the lock, so no descriptor is missed.
    fn seal_peer_tokens(&mut self) {
        let places = match crate::peer::token_places_in(self.lock.store()) {
            Ok(places) => places,
            Err(e) => return self.left.undone.push(e),
        };
        let mut moved = true;
        for place in &places {
            moved &= self.move_out(&place.secret, std::slice::from_ref(place));
        }
        if moved {
            let kind = Secret::PeerToken { id: String::new() }.kind();
            self.seal_listed(kind, secret::peer_tokens(self.lock.store()));
        }
    }

    /// Not a [`Step`]: the files say if it is done, and a key that waits, as one with a path that
    /// is too long, gets its passphrase at the first start that can give it.
    fn encrypt_peer_key(&mut self, peer_key: &KeyLock<'_>, host: &Host<'_>) {
        let done = peer_key.encrypt_existing(&self.lock, host.add_passphrase, self.reached);
        self.left.undone.extend(done.err());
    }

    fn seal_listed(&mut self, kind: &str, secrets: Result<Vec<Secret>, String>) {
        match secrets {
            Ok(secrets) => self.seal_kind(kind, &secrets),
            Err(e) => self.left.undone.push(anyhow::Error::msg(e)),
        }
    }

    /// Whether no settings file of `places` holds a value of `secret` that waits for its move. A
    /// kind that is sealed for good takes nothing from the settings.
    fn move_out(&mut self, secret: &Secret, places: &[TokenInSettings]) -> bool {
        if self.record.names(secret.kind()) {
            return true;
        }
        places
            .iter()
            .filter(|place| place.secret == *secret)
            .all(|place| {
                let moved = self.move_value(place);
                self.is_done(secret, moved)
            })
    }

    /// Moves the value that the settings file of `place` holds to the file of its secret. The
    /// value leaves the settings last, once the other file opens: a stop before that leaves it
    /// in both, and the next start ends the move.
    fn move_value(&mut self, place: &TokenInSettings) -> Result<(), NotSealed> {
        let store = self.lock.store();
        let settings = store.join(place.file.as_ref());
        let Some(text) = settings_text(&settings)? else {
            return Ok(());
        };
        let Some(taken) = place.taken(&text).map_err(NotSealed::Closed)? else {
            return Ok(());
        };
        let (secret, value) = (&place.secret, &taken.value);
        let path = secret.path_in(store);
        match super::open(&path, secret).map_err(NotSealed::Closed)? {
            Some(kept) if kept != *value => {
                return Err(NotSealed::Closed(Reason::LeftInSettings(
                    place.file.clone(),
                )));
            }
            Some(_) => {}
            None => {
                super::write(&self.lock, &path, secret, value).map_err(NotSealed::Unwritten)?;
                (self.reached)();
            }
        }
        let kept = super::open(&path, secret).map_err(NotSealed::Closed)?;
        if kept.as_ref() != Some(value) {
            return Err(NotSealed::Closed(Reason::Damaged));
        }
        super::write_file(&settings, taken.settings.as_bytes())
            .map_err(|e| NotSealed::Unwritten(Reason::Write(e)))?;
        (self.reached)();
        Ok(())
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
        let mut record = self.record.with_sealed(kind);
        // A plain copy of the token can exist, so the daemon replaces it.
        if kind == Secret::DaemonToken.kind() {
            record = record.with_waiting(kind);
        }
        if let Err(e) = self.keep(record) {
            let error = anyhow::anyhow!("recording that the {kind} is sealed: {e}");
            self.left.undone.push(error);
        }
    }

    /// Whether the file of `secret` is sealed now.
    fn seal_secret(&mut self, secret: &Secret) -> bool {
        let sealed = self.seal_file(secret);
        self.is_done(secret, sealed)
    }

    /// Whether `result`, a part of the work on `secret`, is good; a failure is kept for the
    /// caller of the run.
    fn is_done(&mut self, secret: &Secret, result: Result<(), NotSealed>) -> bool {
        match result {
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

    /// Whether `step` is done, now or at an earlier start.
    fn run_step(&mut self, step: Step, host: &Host<'_>) -> bool {
        let done = self.try_step(step, host);
        let is_done = done.is_ok();
        self.left.undone.extend(done.err());
        is_done
    }

    fn try_step(&mut self, step: Step, host: &Host<'_>) -> anyhow::Result<()> {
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

/// The text of the settings file `path`; `None` only when it does not exist.
fn settings_text(path: &Path) -> Result<Option<Zeroizing<String>>, NotSealed> {
    let closed = |reason| NotSealed::Closed(reason);
    let Some(bytes) = super::read_if_present(path).map_err(|e| closed(Reason::Read(e)))? else {
        return Ok(None);
    };
    match std::str::from_utf8(&bytes) {
        Ok(text) => Ok(Some(Zeroizing::new(text.to_owned()))),
        Err(e) => Err(closed(Reason::Settings(format!(
            "{} is not text: {e}",
            path.display()
        )))),
    }
}

fn is_sealed_at(path: &Path) -> Result<bool, NotSealed> {
    let file = super::read_if_present(path).map_err(|e| NotSealed::Closed(Reason::Read(e)))?;
    Ok(file.is_some_and(|file| blob::is_sealed(&file)))
}

#[cfg(test)]
mod tests;
