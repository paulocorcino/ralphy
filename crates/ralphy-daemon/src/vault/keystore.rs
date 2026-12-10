//! The key store (ADR-0092 D6, amendment 2026-12-10): the identity of each open vault, kept
//! owner-only in the daemon's store and never in the repo, which agents read.
//!
//! Layout: `<store>/vaults/<id>.identity` holds the identity, and `<store>/vaults/<id>.json`
//! the checkout and two times. `<id>` is the first 32 hex digits of the SHA-256 of the
//! canonical checkout path. The password is never kept.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use age::pq;
use age::secrecy::ExposeSecret;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use crate::owner_only;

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
    dir: PathBuf,
}

impl KeyStore {
    /// The key store inside the daemon store `store_dir`.
    pub(crate) fn in_store(store_dir: &Path) -> KeyStore {
        KeyStore {
            dir: store_dir.join("vaults"),
        }
    }

    /// Keeps the identity that opens the vault of `checkout`; the vault is open from now on.
    pub(crate) fn keep(&self, checkout: &Path, identity: &pq::Identity) -> Result<()> {
        owner_only::create_owner_only_dir(&self.dir)?;
        let canonical = canonical(checkout)?;
        let id = vault_id(&canonical);
        let secret = identity.to_string();
        owner_only::write_owner_only(
            &self.identity_path_of(&id),
            secret.expose_secret().as_bytes(),
        )?;
        let now = jiff::Timestamp::now().to_string();
        let record = Record {
            checkout: canonical.display().to_string(),
            opened: now.clone(),
            last_check: now,
        };
        let json = serde_json::to_vec_pretty(&record).context("serializing a vault record")?;
        owner_only::write_owner_only(&self.record_path_of(&id), &json)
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
        let listing = match std::fs::read_dir(&self.dir) {
            Ok(listing) => listing,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("listing {}", self.dir.display())),
        };
        let mut open = Vec::new();
        for entry in listing {
            let path = entry
                .with_context(|| format!("listing {}", self.dir.display()))?
                .path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            match open_vault(&path) {
                Ok(vault) => open.push(vault),
                Err(e) => tracing::warn!(error = format!("{e:#}"), "a vault record is unreadable"),
            }
        }
        Ok(open)
    }

    /// The identity kept for the vault of `checkout`, or `None` when it is not open.
    pub(crate) fn identity(&self, checkout: &Path) -> Result<Option<pq::Identity>> {
        let path = self.identity_path(checkout)?;
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => zeroize::Zeroizing::new(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        // The parse error is not kept: it could quote the file.
        match pq::Identity::from_str(text.trim()) {
            Ok(identity) => Ok(Some(identity)),
            Err(_) => anyhow::bail!("{} does not hold an age identity", path.display()),
        }
    }

    /// The file that holds the identity of the vault of `checkout`.
    pub(crate) fn identity_path(&self, checkout: &Path) -> Result<PathBuf> {
        Ok(self.identity_path_of(&vault_id(&canonical(checkout)?)))
    }

    fn identity_path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.identity"))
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

fn canonical(checkout: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(checkout)
        .with_context(|| format!("resolving the checkout {}", checkout.display()))
}

/// The first 32 hex digits of the SHA-256 of the canonical checkout path.
fn vault_id(canonical: &Path) -> String {
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let head: Vec<u8> = digest.iter().take(16).copied().collect();
    data_encoding::HEXLOWER.encode(&head)
}
