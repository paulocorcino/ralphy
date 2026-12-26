//! A secret that an older version of Ralphy kept in a settings file: its value moves to a file
//! of its own, and the settings stay readable (ADR-0109 D2). A store with no first sealing can
//! still hold the value in its settings.

use std::borrow::Cow;
use std::path::Path;

use zeroize::Zeroizing;

use super::error::{Reason, SealedError};
use super::lock::StoreLock;
use super::secret::Secret;
use super::{noted, parse_text, read_if_present, record, KEPT};

/// Where an older version kept `secret`: in the file `file` of the store, with other settings.
#[derive(Debug, Clone)]
pub struct TokenInSettings {
    pub secret: Secret,
    pub file: Cow<'static, str>,
    /// What the text of `file` holds of the secret; `None` when it holds nothing. The error
    /// quotes no text of the file: it could be the secret.
    pub take: fn(&str) -> anyhow::Result<Option<Taken>>,
}

/// A settings text, cut in two.
pub struct Taken {
    /// The value of the secret, as its own file holds it.
    pub value: Zeroizing<Vec<u8>>,
    /// The settings with no secret.
    pub settings: String,
}

impl std::fmt::Debug for Taken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Taken").finish_non_exhaustive()
    }
}

impl TokenInSettings {
    /// What `parse` reads in the value of the secret of `store`, whose settings file holds
    /// `settings`; `None` when there is no value. The caller reads the settings first: a move
    /// that runs meanwhile writes the value to its own file before it leaves the settings.
    pub fn open<T>(
        &self,
        store: &Path,
        settings: &str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Result<Option<T>, SealedError> {
        let read = self
            .value(store, settings)
            .and_then(|value| value.map(|value| parse_text(&value, parse)).transpose());
        noted(&self.secret.path_in(store), &self.secret, read)
    }

    /// A value in the settings counts only while the first sealing did not reach this kind and
    /// no other value is in the file of the secret.
    fn value(&self, store: &Path, settings: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Reason> {
        let in_settings = self.taken(settings)?.map(|taken| taken.value);
        // The record is read before the file: the first sealing writes them in the other order.
        let only_sealed = record::read(store)
            .map_err(Reason::Record)?
            .names(self.secret.kind());
        let kept = super::open(&self.secret.path_in(store), &self.secret)?;
        match (kept, in_settings) {
            (Some(kept), Some(plain)) if kept != plain => {
                Err(Reason::LeftInSettings(self.file.clone()))
            }
            (None, Some(_)) if only_sealed => Err(Reason::LeftInSettings(self.file.clone())),
            (None, in_settings) => Ok(in_settings),
            (Some(kept), _) => Ok(Some(kept)),
        }
    }

    pub(super) fn taken(&self, settings: &str) -> Result<Option<Taken>, Reason> {
        (self.take)(settings)
            .map_err(|e| Reason::Settings(format!("the file {} does not read: {e}", self.file)))
    }

    /// Writes `value` to the file of the secret, then `settings` to the settings file `path`;
    /// `None` deletes a file. One lock covers both, so a first sealing never sees one new file
    /// beside one old file.
    pub fn save(
        &self,
        path: &Path,
        value: Option<&[u8]>,
        settings: Option<&str>,
    ) -> Result<(), SealedError> {
        let store = self.store_of(path);
        StoreLock::take(store)
            .map_err(Reason::Write)
            .and_then(|lock| self.write_both(&lock, path, value, settings))
            .map(|()| KEPT.opened(store, &self.secret))
            .map_err(|reason| SealedError::new(&self.secret, reason))
    }

    /// Writes `value` in the place of the one in use, when `is_known` accepts the settings and
    /// the value that the store has now; else it writes nothing and gives `false`. One lock
    /// covers the read and the write.
    pub(crate) fn replace(
        &self,
        path: &Path,
        value: &[u8],
        is_known: impl FnOnce(&str, &str) -> bool,
    ) -> Result<bool, SealedError> {
        let store = self.store_of(path);
        let replaced = self
            .replace_known(store, path, value, is_known)
            .map_err(|reason| SealedError::new(&self.secret, reason))?;
        if replaced {
            KEPT.opened(store, &self.secret);
        }
        Ok(replaced)
    }

    fn replace_known(
        &self,
        store: &Path,
        path: &Path,
        value: &[u8],
        is_known: impl FnOnce(&str, &str) -> bool,
    ) -> Result<bool, Reason> {
        let lock = StoreLock::take(store).map_err(Reason::Write)?;
        let Some(settings) = read_if_present(path).map_err(Reason::Read)? else {
            return Ok(false);
        };
        let not_text = |_| Reason::Settings(format!("the file {} is not text", self.file));
        let settings = std::str::from_utf8(&settings).map_err(not_text)?;
        let Some(now) = self.value(store, settings)? else {
            return Ok(false);
        };
        if !parse_text(&now, |now| Some(is_known(settings, now)))? {
            return Ok(false);
        }
        let taken = self.taken(settings)?;
        let settings = taken.as_ref().map_or(settings, |taken| &taken.settings);
        self.write_both(&lock, path, Some(value), Some(settings))?;
        Ok(true)
    }

    /// The store whose settings file is `path`: as many folders up as `file` goes down.
    fn store_of<'a>(&self, path: &'a Path) -> &'a Path {
        let depth = Path::new(self.file.as_ref()).components().count();
        path.ancestors().nth(depth).unwrap_or(Path::new(""))
    }

    fn write_both(
        &self,
        lock: &StoreLock<'_>,
        path: &Path,
        value: Option<&[u8]>,
        settings: Option<&str>,
    ) -> Result<(), Reason> {
        let secret = self.secret.path_in(lock.store());
        match value {
            Some(value) => super::write(lock, &secret, &self.secret, value)?,
            None => delete_if_present(&secret).map_err(Reason::Write)?,
        }
        match settings {
            Some(settings) => super::write_file(path, settings.as_bytes()),
            None => delete_if_present(path),
        }
        .map_err(Reason::Write)
    }
}

fn delete_if_present(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("deleting {}: {e}", path.display()))
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests;
