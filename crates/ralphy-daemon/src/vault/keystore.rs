//! The key store (ADR-0092 D6, amendment 2026-12-10): the identity of each open vault, kept
//! owner-only in the daemon's store and never in the repo, which agents read.
//!
//! Layout: `<store>/vaults/<id>.identity` holds the identity, `<store>/vaults/<id>.json` the
//! checkout and two times, and `<id>.uses.jsonl` the record of uses. `<id>` is the first 32
//! hex digits of the SHA-256 of the canonical checkout path. The password is never kept.
//! After a merge conflict (D16), `<id>.other.ralphy.vault` keeps the side the operator did
//! not pick, and `<id>.old.identity` the identity set aside when the picked side has another
//! one, or while the identity of the vault is replaced. `<id>.outside.json` lists
//! the files outside the checkout that this host follows: the absolute paths the operator added
//! here. The list is never in the vault file.
//! `<id>.grants.json` keeps the SHA-256 of each relay grant this host made for the checkout,
//! and `peers.grants.json` the relay grants this host keeps for the checkouts of its peers.
//! `<id>.last.ralphy.vault` is the vault file as this daemon last wrote it (D2c).

use std::path::{Path, PathBuf};
use std::str::FromStr;

use age::pq;
use age::secrecy::ExposeSecret;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use crate::owner_only;
use crate::sealed::{self, Secret, StoreLock};

/// The record beside an identity: which checkout it opens, and when.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Record {
    checkout: String,
    /// RFC 3339.
    opened: String,
    /// RFC 3339.
    last_check: String,
}

/// The `vaults` folder of a daemon store.
#[derive(Debug, Clone)]
pub(crate) struct KeyStore {
    /// The daemon store.
    store: PathBuf,
    dir: PathBuf,
}

impl KeyStore {
    /// The key store inside the daemon store `store_dir`.
    pub(crate) fn in_store(store_dir: &Path) -> KeyStore {
        KeyStore {
            store: store_dir.to_path_buf(),
            dir: store_dir.join("vaults"),
        }
    }

    /// Keeps the identity that opens the vault of `checkout`; the vault is open from now on.
    pub(crate) fn keep(&self, checkout: &Path, identity: &pq::Identity) -> Result<()> {
        owner_only::create_owner_only_dir(&self.dir)?;
        let canonical = canonical(checkout)?;
        let id = vault_id(&canonical);
        self.write_identity(&Secret::VaultIdentity { id: id.clone() }, identity)?;
        let now = jiff::Timestamp::now().to_string();
        let record = Record {
            checkout: canonical.display().to_string(),
            opened: now.clone(),
            last_check: now,
        };
        let json = serde_json::to_vec_pretty(&record).context("serializing a vault record")?;
        owner_only::write_owner_only(&self.record_path_of(&id), &json)
    }

    /// Keeps `new` as the identity of the vault of `checkout`, with `old`, the one it replaces,
    /// set aside first: a stop between the two writes leaves both opening the vault.
    pub(crate) fn replace(
        &self,
        checkout: &Path,
        old: &pq::Identity,
        new: &pq::Identity,
    ) -> Result<()> {
        let id = vault_id(&canonical(checkout)?);
        self.write_identity(&Secret::OldVaultIdentity { id: id.clone() }, old)?;
        self.write_identity(&Secret::VaultIdentity { id }, new)
    }

    fn write_identity(&self, secret: &Secret, identity: &pq::Identity) -> Result<()> {
        let text = identity.to_string();
        sealed::seal_owner_only(&self.store, secret, text.expose_secret().as_bytes())?;
        Ok(())
    }

    /// Whether an identity kept now is sealed, and not written in a plain file.
    pub(crate) fn seals(&self) -> Result<bool> {
        Ok(sealed::protection_level(&self.store)?.is_some())
    }

    /// Records that the operator gave the right password of the open vault of `checkout` at
    /// `now`: the password check of D7 starts again from there.
    pub(crate) fn checked(&self, checkout: &Path, now: jiff::Timestamp) -> Result<()> {
        let path = self.record_path_of(&vault_id(&canonical(checkout)?));
        let mut record = read_record(&path)?;
        record.last_check = now.to_string();
        let json = serde_json::to_vec_pretty(&record).context("serializing a vault record")?;
        owner_only::write_owner_only(&path, &json)
    }

    /// Every vault open on this host: its checkout and the time of its last password check.
    /// A record that cannot be read is logged and left out.
    pub(crate) fn open_vaults(&self) -> Result<Vec<OpenVault>> {
        let mut open = Vec::new();
        for path in self.record_paths()? {
            match open_vault(&path) {
                Ok(vault) if self.is_open(&vault.id) => open.push(vault),
                Ok(_closed) => {}
                Err(e) => tracing::warn!(error = format!("{e:#}"), "a vault record is unreadable"),
            }
        }
        Ok(open)
    }

    /// Whether the vault `id` is open: its identity is kept and opens. An identity that a merge
    /// conflict set aside, or that does not open, leaves the vault closed.
    fn is_open(&self, id: &str) -> bool {
        match self.read_identity(&Secret::VaultIdentity { id: id.to_owned() }) {
            Ok(identity) => identity.is_some(),
            // At `debug`: the attention list asks every few seconds.
            Err(e) => {
                tracing::debug!(error = format!("{e:#}"), "a vault reads as closed");
                false
            }
        }
    }

    /// The identity kept for the vault of `checkout`, or `None` when it is not open. One that
    /// does not open is an error; [`open_identity`](Self::open_identity) reads it as closed.
    pub(crate) fn identity(&self, checkout: &Path) -> Result<Option<pq::Identity>> {
        let id = vault_id(&canonical(checkout)?);
        self.read_identity(&Secret::VaultIdentity { id })
    }

    /// The identity that opens the vault of `checkout`, or `None` when the vault reads as
    /// closed. An identity that does not open is logged and kept, and the vault is closed until
    /// its password opens it (ADR-0109 D5).
    pub(crate) fn open_identity(&self, checkout: &Path) -> Result<Option<pq::Identity>> {
        let id = vault_id(&canonical(checkout)?);
        let read = self.read_identity(&Secret::VaultIdentity { id });
        Ok(read.unwrap_or_else(|e| {
            tracing::warn!(error = format!("{e:#}"), "a vault reads as closed");
            None
        }))
    }

    /// The identity set aside for the vault of `checkout`, if any.
    pub(crate) fn old_identity(&self, checkout: &Path) -> Result<Option<pq::Identity>> {
        let id = vault_id(&canonical(checkout)?);
        self.read_identity(&Secret::OldVaultIdentity { id })
    }

    fn read_identity(&self, secret: &Secret) -> Result<Option<pq::Identity>> {
        let parse = |text: &str| pq::Identity::from_str(text.trim()).ok();
        Ok(sealed::open_text(
            &secret.path_in(&self.store),
            secret,
            parse,
        )?)
    }

    /// Sets the kept identity aside: the vault reads as closed until a password opens it.
    pub(crate) fn set_aside(&self, checkout: &Path) -> Result<()> {
        self.rename_identity(
            &self.identity_path(checkout)?,
            &self.old_identity_path(checkout)?,
        )
    }

    /// Keeps the identity that was set aside again: it opens the vault once more.
    pub(crate) fn take_back(&self, checkout: &Path) -> Result<()> {
        self.rename_identity(
            &self.old_identity_path(checkout)?,
            &self.identity_path(checkout)?,
        )
    }

    /// Under the store lock: a move of the store key writes each identity again, and a rename
    /// between its read and its write would lose one.
    fn rename_identity(&self, from: &Path, to: &Path) -> Result<()> {
        let _lock = StoreLock::take(&self.store).map_err(anyhow::Error::msg)?;
        std::fs::rename(from, to).with_context(|| format!("renaming {}", from.display()))
    }

    /// Deletes the identity set aside, once the password opened the vault with its new one.
    pub(crate) fn forget_old(&self, checkout: &Path) -> Result<()> {
        let id = vault_id(&canonical(checkout)?);
        Ok(sealed::remove_sealed(
            &self.store,
            &Secret::OldVaultIdentity { id },
        )?)
    }

    /// Deletes the identity of the vault of `checkout`, and the one set aside: neither opens the
    /// vault file that is there now.
    pub(crate) fn forget(&self, checkout: &Path) -> Result<()> {
        let id = vault_id(&canonical(checkout)?);
        sealed::remove_sealed(&self.store, &Secret::VaultIdentity { id })?;
        self.forget_old(checkout)
    }

    /// The file that keeps the side of a merge conflict the operator did not pick.
    pub(crate) fn other_side_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(self.dir.join(format!("{id}.other.ralphy.vault")))
    }

    /// The copy of the vault file of `checkout` as this daemon last wrote it.
    pub(crate) fn last_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(self.dir.join(format!("{id}.last.ralphy.vault")))
    }

    /// Keeps `bytes` owner-only as the vault file of `checkout` this daemon last wrote.
    pub(crate) fn keep_last(&self, checkout: &Path, bytes: &[u8]) -> Result<()> {
        owner_only::create_owner_only_dir(&self.dir)?;
        owner_only::write_owner_only(&self.last_path(checkout)?, bytes)
            .context("keeping a copy of the vault in the store")
    }

    /// Deletes the copy of the vault file of `checkout` this daemon last wrote, if any.
    pub(crate) fn forget_last(&self, checkout: &Path) -> Result<()> {
        let path = self.last_path(checkout)?;
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("deleting {}", path.display()))
            }
            Ok(()) | Err(_) => Ok(()),
        }
    }

    /// Makes the folder of the key store, owner-only.
    pub(crate) fn make_dir(&self) -> Result<()> {
        owner_only::create_owner_only_dir(&self.dir)
    }

    /// The absolute paths of the files outside the checkout that this host follows for the
    /// vault of `checkout`.
    pub(crate) fn outside(&self, checkout: &Path) -> Result<Vec<String>> {
        read_list(&self.outside_path(checkout)?)
    }

    /// Keeps `paths` as the files outside the checkout that this host follows, owner-only.
    pub(crate) fn set_outside(&self, checkout: &Path, paths: &[String]) -> Result<()> {
        owner_only::create_owner_only_dir(&self.dir)?;
        let json = serde_json::to_vec_pretty(paths).context("serializing the outside paths")?;
        owner_only::write_owner_only(&self.outside_path(checkout)?, &json)
    }

    /// The hashes of the relay grants this host made for the checkout at `checkout`.
    pub(crate) fn grants_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(self.dir.join(format!("{id}.grants.json")))
    }

    /// The relay grants this host keeps for the checkouts of its peers.
    pub(crate) fn peer_grants_path(&self) -> PathBuf {
        Secret::PeerGrants.path_in(&self.store)
    }

    fn outside_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(self.dir.join(format!("{id}.outside.json")))
    }

    /// The file that holds the identity of the vault of `checkout` that a replacement set aside.
    pub(crate) fn old_identity_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(Secret::OldVaultIdentity { id }.path_in(&self.store))
    }

    /// The file that holds the identity of the vault of `checkout`.
    pub(crate) fn identity_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(Secret::VaultIdentity { id }.path_in(&self.store))
    }

    /// The record of uses of the vault of `checkout`, beside its identity (D13).
    pub(crate) fn uses_path(&self, checkout: &Path) -> Result<PathBuf> {
        let id = vault_id(&canonical(checkout)?);
        Ok(self.dir.join(format!("{id}.uses.jsonl")))
    }

    /// The checkouts whose vault is open here, as their records name them. A record that does
    /// not read is logged and left out.
    pub(crate) fn checkouts(&self) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for path in self.record_paths()? {
            match read_record(&path) {
                Ok(record) => found.push(PathBuf::from(record.checkout)),
                Err(e) => tracing::warn!(error = format!("{e:#}"), "skipped a vault record"),
            }
        }
        Ok(found)
    }

    /// The path of each vault record in the key store; none when the store has no folder yet.
    fn record_paths(&self) -> Result<Vec<PathBuf>> {
        let listing = match std::fs::read_dir(&self.dir) {
            Ok(listing) => listing,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("listing {}", self.dir.display())),
        };
        let mut paths = Vec::new();
        for item in listing {
            let path = item.context("listing the key store")?.path();
            if is_record(&path) {
                paths.push(path);
            }
        }
        Ok(paths)
    }

    fn record_path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
}

/// An open vault, as its record in the key store names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenVault {
    /// The record's file stem: the vault id.
    pub(crate) id: String,
    /// The canonical path of the checkout.
    pub(crate) checkout: PathBuf,
    pub(crate) last_check: jiff::Timestamp,
}

/// The JSON list in the key store file at `path`; empty when there is no file.
pub(super) fn read_list<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

fn read_record(path: &Path) -> Result<Record> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

fn open_vault(path: &Path) -> Result<OpenVault> {
    let record = read_record(path)?;
    let last_check = record
        .last_check
        .parse()
        .with_context(|| format!("reading the last check time of {}", path.display()))?;
    let id = path
        .file_stem()
        .with_context(|| format!("{} names no file", path.display()))?;
    Ok(OpenVault {
        id: id.to_string_lossy().into_owned(),
        checkout: PathBuf::from(record.checkout),
        last_check,
    })
}

/// Whether `path` is the record of a vault, `<id>.json`, and not a list beside it.
fn is_record(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    path.extension().is_some_and(|ext| ext == "json") && stem.is_some_and(|s| !s.contains('.'))
}

fn canonical(checkout: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(checkout)
        .with_context(|| format!("resolving the checkout {}", checkout.display()))
}

/// The first 32 hex digits of the SHA-256 of the canonical checkout path.
pub(crate) fn vault_id(canonical: &Path) -> String {
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let head: Vec<u8> = digest.iter().take(16).copied().collect();
    data_encoding::HEXLOWER.encode(&head)
}
