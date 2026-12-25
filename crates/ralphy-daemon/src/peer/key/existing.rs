//! What the start of the daemon does to the peer key, inside the first sealing:
//! it deletes the generations that no pointer names, and makes the first
//! generation from the key of an older version, which has no passphrase
//! (ADR-0110 D2, D6). Only a copy of the key is changed.

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};

use super::generation::{self, Generation};
use super::{
    check, current_key, exists, key_body, key_path_in, owner_only, passphrase, read_header, sealed,
    without, KeyHeader, KeyLock, NewKey,
};
use crate::sealed::StoreLock;

/// What encrypts the key file of a [`NewKey`] with its passphrase.
pub(crate) type AddPassphrase<'a> = &'a dyn Fn(&NewKey<'_>) -> Result<()>;

/// The key of an older version, as its file says.
struct Old {
    path: PathBuf,
    header: KeyHeader,
}

/// The lock for the work that this start has on the peer key of `store`; `None`
/// when there is none. Take it before the store lock (see [`KeyLock`]).
pub(crate) fn lock_for_work(store: &Path) -> Result<Option<KeyLock<'_>>> {
    let has_work = exists(&key_path_in(store))? || !generation::unnamed(store)?.is_empty();
    has_work.then(|| KeyLock::take(store)).transpose()
}

impl KeyLock<'_> {
    /// Deletes the files of each generation that no pointer names: a stop can
    /// leave a copy of the key in clear there. It says which it could not. With
    /// a pointer that does not read, it deletes nothing.
    pub(crate) fn sweep(&self, lock: &StoreLock<'_>) -> Vec<anyhow::Error> {
        match generation::unnamed(self.store()) {
            Ok(unnamed) => unnamed
                .iter()
                .filter_map(|one| one.remove(lock).err())
                .collect(),
            Err(e) => vec![e],
        }
    }

    /// Makes the first generation from the key of an older version, then
    /// deletes that key. After a failure or a stop the old key is still the one
    /// in use, unless the pointer already names the new one. `reached` is
    /// called after each write: a test stops there.
    pub(crate) fn encrypt_existing(
        &self,
        lock: &StoreLock<'_>,
        add_passphrase: AddPassphrase<'_>,
        reached: &mut dyn FnMut(),
    ) -> Result<()> {
        let Some(old) = self.old_key()? else {
            return Ok(());
        };
        if generation::current(self.store())?.is_none() {
            self.first_generation(lock, &old, add_passphrase, reached)
                .context("the SSH key of Ralphy stays in use with no passphrase from Ralphy")?;
        }
        self.delete_old(&old, reached)
    }

    fn old_key(&self) -> Result<Option<Old>> {
        let path = key_path_in(self.store());
        if !exists(&path)? {
            return Ok(None);
        }
        let header = read_header(&sealed::read_plain(&path)?)
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(Some(Old { path, header }))
    }

    fn first_generation(
        &self,
        lock: &StoreLock<'_>,
        old: &Old,
        add_passphrase: AddPassphrase<'_>,
        reached: &mut dyn FnMut(),
    ) -> Result<()> {
        ensure!(
            !old.header.encrypted,
            "{} already has a passphrase, which Ralphy does not know, so it stays as it is",
            old.path.display()
        );
        let generation = Generation::random()?;
        let path = generation.key_path(self.store());
        generation::ensure_ssh_can_name(&path)?;
        passphrase::mint(lock, &generation)
            .and_then(|passphrase| {
                reached();
                let copy = NewKey {
                    path: &path,
                    passphrase: &passphrase,
                };
                encrypt_copy(old, &copy, add_passphrase, reached)
            })
            .and_then(|()| generation::point_at(self.store(), &generation))
            .map_err(|why| without(why, generation.remove(lock)))?;
        reached();
        Ok(())
    }

    /// Deletes `old`, once the key in use opens and is the same key. The key
    /// goes last: while it is there, the next start ends this.
    fn delete_old(&self, old: &Old, reached: &mut dyn FnMut()) -> Result<()> {
        let stays = || format!("{} is not deleted", old.path.display());
        let key = current_key(self.store())
            .with_context(stays)?
            .context("the SSH key in use does not open")
            .with_context(stays)?;
        let header = read_header(&sealed::read_plain(&key.path)?).with_context(stays)?;
        ensure!(
            header.encrypted && header.public_body == old.header.public_body,
            "{} is another key than the one Ralphy uses, so it stays. Add each host that you \
             added with an older version of Ralphy again, then delete the file",
            old.path.display()
        );
        for file in [&generation::public_path(&old.path), &old.path] {
            generation::remove_file(file)?;
            reached();
        }
        Ok(())
    }
}

/// Writes `old` to the files of `copy`, and encrypts it there with `add_passphrase`.
fn encrypt_copy(
    old: &Old,
    copy: &NewKey<'_>,
    add_passphrase: AddPassphrase<'_>,
    reached: &mut dyn FnMut(),
) -> Result<()> {
    // No temporary file: every name that can hold the key in clear is one that
    // the sweep knows.
    owner_only::append_owner_only(copy.path, &sealed::read_plain(&old.path)?)?;
    reached();
    add_passphrase(copy)?;
    reached();
    let line = format!("{}\n", old.public_line());
    owner_only::write_owner_only(&generation::public_path(copy.path), line.as_bytes())?;
    // The line is of the old key, so this also proves that the key is the same.
    check(copy.path)?;
    reached();
    Ok(())
}

impl Old {
    /// The line of the public file when it is of this key, for its comment;
    /// else one from the key file.
    fn public_line(&self) -> String {
        let text = std::fs::read_to_string(generation::public_path(&self.path));
        text.ok()
            .and_then(|text| text.trim().lines().next().map(str::to_owned))
            .filter(|line| key_body(line) == Some(&self.header.public_body))
            .unwrap_or_else(|| self.header.public_line())
    }
}

#[cfg(test)]
mod tests;
