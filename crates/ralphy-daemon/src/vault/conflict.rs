//! A merge conflict picks one whole vault (ADR-0092 D16). The two sides are read from the
//! index stages through `ralphy-git-read`; the picked side is written to the working tree and
//! captured again by hash; the other side is kept owner-only in the key store, to copy items
//! from, until the operator discards it. No git command changes the repo (D2).

use std::path::Path;

use age::pq;
use anyhow::Context;

use super::body::{Body, Entry, Secret};
use super::capture::{self, BodyError, Outcome};
use super::entries::{self, Captured, EntryError, Snapshot};
use super::format;
use super::keystore::KeyStore;
use super::verbs::read_optional;
use super::FILE_NAME;
use crate::owner_only;

/// One side of a merge conflict of the vault file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Ours,
    Theirs,
}

impl Side {
    pub(crate) const BOTH: [Side; 2] = [Side::Ours, Side::Theirs];

    /// The name of the side in a verb's payload and reply.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Side::Ours => "ours",
            Side::Theirs => "theirs",
        }
    }

    /// The side called `name`, or `None` for any other word.
    pub(crate) fn of(name: &str) -> Option<Side> {
        Side::BOTH.into_iter().find(|side| side.name() == name)
    }

    fn stage(self) -> u8 {
        match self {
            Side::Ours => 2,
            Side::Theirs => 3,
        }
    }

    fn other(self) -> Side {
        match self {
            Side::Ours => Side::Theirs,
            Side::Theirs => Side::Ours,
        }
    }
}

/// Why a conflict step did not do its work; the error never names a value of the vault.
#[derive(Debug)]
pub(crate) enum ConflictError {
    /// Git does not report the vault file as unmerged.
    NotInConflict,
    /// The picked side is not a vault file.
    NotAVault,
    /// The other side of an earlier conflict is still kept.
    OtherSideKept,
    /// No other side is kept for this vault.
    NoOtherSide,
    /// The item is not one that only the other side holds.
    NotOnlyOnOtherSide,
    Git(anyhow::Error),
    Disk(anyhow::Error),
    Body(BodyError),
    Entry(EntryError),
}

/// One side of the conflict, with its body when an identity of this host opens it.
pub(crate) struct SideView {
    pub(crate) side: Side,
    pub(crate) body: Option<Body>,
}

/// What a pick left: an open vault, captured again, or a vault closed until its password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Picked {
    Open { recaptured: usize },
    Closed,
}

/// The items only the other side holds: an entry whose current content the vault never
/// kept, and a secret whose name the vault does not have.
#[derive(Debug, Default)]
pub(crate) struct Only {
    /// Whether the identity of the vault opens the other side.
    pub(crate) opens: bool,
    pub(crate) entries: Vec<Entry>,
    pub(crate) secrets: Vec<Secret>,
}

/// One item of the other side to copy into the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Item {
    Entry(String),
    Secret(String),
}

/// The two sides, or `None` when git does not report the vault file as unmerged.
pub(crate) fn sides(
    checkout: &Path,
    keys: &KeyStore,
) -> Result<Option<Vec<SideView>>, ConflictError> {
    if !in_conflict(checkout)? {
        return Ok(None);
    }
    let identity = known_identity(checkout, keys)?;
    let mut views = Vec::new();
    for side in Side::BOTH {
        let bytes = side_bytes(checkout, side)?;
        let body = identity.as_ref().and_then(|id| opens(&bytes, id));
        views.push(SideView { side, body });
    }
    Ok(Some(views))
}

/// Writes `side` to the vault file and keeps the other side. A side the identity of the
/// vault opens is captured again by hash; a side with another identity sets the identity
/// aside, so the vault is closed until that side's password opens it.
pub(crate) fn pick(checkout: &Path, keys: &KeyStore, side: Side) -> Result<Picked, ConflictError> {
    if !in_conflict(checkout)? {
        return Err(ConflictError::NotInConflict);
    }
    let other_path = keys
        .other_side_path(checkout)
        .map_err(ConflictError::Disk)?;
    if other_path.try_exists().map_err(|e| disk(e, &other_path))? {
        return Err(ConflictError::OtherSideKept);
    }
    let picked = side_bytes(checkout, side)?;
    if !format::has_header(&picked) {
        return Err(ConflictError::NotAVault);
    }
    let other = side_bytes(checkout, side.other())?;
    keys.make_dir().map_err(ConflictError::Disk)?;
    owner_only::write_owner_only(&other_path, &other).map_err(ConflictError::Disk)?;
    capture::write_whole(checkout, keys, &picked).map_err(ConflictError::Disk)?;
    settle_identity(checkout, keys, &picked)
}

/// What only the other side holds, or `None` when no other side is kept. While the vault is
/// closed the kept side is reported with no item: the items are read against the open vault.
pub(crate) fn other(checkout: &Path, keys: &KeyStore) -> Result<Option<Only>, ConflictError> {
    match other_of_open(checkout, keys) {
        Err(ConflictError::Body(BodyError::Closed)) => Ok(Some(Only::default())),
        answer => answer,
    }
}

fn other_of_open(checkout: &Path, keys: &KeyStore) -> Result<Option<Only>, ConflictError> {
    let path = keys
        .other_side_path(checkout)
        .map_err(ConflictError::Disk)?;
    let Some(bytes) = read_optional(&path).map_err(ConflictError::Disk)? else {
        return Ok(None);
    };
    let vault = capture::read_open(checkout, keys).map_err(ConflictError::Body)?;
    let identity = keys.identity(checkout).map_err(ConflictError::Disk)?;
    let Some(other) = identity.as_ref().and_then(|id| opens(&bytes, id)) else {
        return Ok(Some(Only::default()));
    };
    Ok(Some(only(&vault, &other)))
}

/// Copies one item that only the other side holds into the vault.
pub(crate) fn copy(checkout: &Path, keys: &KeyStore, item: &Item) -> Result<(), ConflictError> {
    let only = other_of_open(checkout, keys)?.ok_or(ConflictError::NoOtherSide)?;
    match item {
        Item::Entry(path) => copy_entry(checkout, keys, &only, path),
        Item::Secret(name) => copy_secret(checkout, keys, only, name),
    }
}

/// Deletes the kept other side; `false` when none was kept.
pub(crate) fn discard(checkout: &Path, keys: &KeyStore) -> Result<bool, ConflictError> {
    let path = keys
        .other_side_path(checkout)
        .map_err(ConflictError::Disk)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(disk(e, &path)),
    }
}

/// Runs after a password opened the vault, and after its identity was replaced. When an
/// identity was set aside, the kept other
/// side is sealed again to the new identity, so it still reads, and the old identity is
/// deleted (D16).
pub(crate) fn opened(checkout: &Path, keys: &KeyStore) {
    if let Err(e) = adopt(checkout, keys) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the identity set aside was not deleted"
        );
    }
}

fn adopt(checkout: &Path, keys: &KeyStore) -> anyhow::Result<()> {
    let Some(old) = keys.old_identity(checkout)? else {
        return Ok(());
    };
    let new = keys
        .identity(checkout)?
        .context("the vault that was just opened has no identity")?;
    let path = keys.other_side_path(checkout)?;
    let kept = read_optional(&path)?;
    if let Some((bytes, body)) = kept.and_then(|b| opens(&b, &old).map(|body| (b, body))) {
        let sealed = format::write_body(&bytes, &new, &body).context("sealing the other side")?;
        owner_only::write_owner_only(&path, &sealed)?;
    }
    keys.forget_old(checkout)
}

fn copy_entry(
    checkout: &Path,
    keys: &KeyStore,
    only: &Only,
    path: &str,
) -> Result<(), ConflictError> {
    let entry = only.entries.iter().find(|e| e.path == path);
    let entry = entry.ok_or(ConflictError::NotOnlyOnOtherSide)?;
    let version = entry
        .versions
        .last()
        .ok_or(ConflictError::NotOnlyOnOtherSide)?;
    let time = capture::now();
    let file = Snapshot {
        content: &version.content,
        executable: entry.executable,
        time: &time,
    };
    let (_, added) = capture::change(checkout, keys, |body| entries::add(body, path, file))
        .map_err(ConflictError::Body)?;
    note_dropped(checkout, added)
}

fn copy_secret(
    checkout: &Path,
    keys: &KeyStore,
    only: Only,
    name: &str,
) -> Result<(), ConflictError> {
    let secret = only.secrets.into_iter().find(|s| s.name == name);
    let secret = secret.ok_or(ConflictError::NotOnlyOnOtherSide)?;
    let (_, added) = capture::change(checkout, keys, |body| entries::add_secret(body, secret))
        .map_err(ConflictError::Body)?;
    note_dropped(checkout, added)
}

/// Counts the earlier versions a copy let go, or gives back why the copy was refused.
fn note_dropped(checkout: &Path, added: Result<Captured, EntryError>) -> Result<(), ConflictError> {
    if let Captured::Recorded { dropped } = added.map_err(ConflictError::Entry)? {
        capture::add_dropped(checkout, dropped);
    }
    Ok(())
}

/// The items of `other` that `vault` does not hold.
fn only(vault: &Body, other: &Body) -> Only {
    let entries = other.entries.iter().filter(|e| !holds_entry(vault, e));
    let secrets = other.secrets.iter();
    let secrets = secrets.filter(|s| !vault.secrets.iter().any(|v| v.name == s.name));
    Only {
        opens: true,
        entries: entries.cloned().collect(),
        secrets: secrets.cloned().collect(),
    }
}

/// Whether `vault` kept the current content of `entry` among the versions of its path.
fn holds_entry(vault: &Body, entry: &Entry) -> bool {
    let Some(current) = entry.versions.last() else {
        return true;
    };
    let same = vault.entries.iter().find(|v| v.path == entry.path);
    same.is_some_and(|v| v.versions.iter().any(|kept| kept.hash == current.hash))
}

/// After the pick: capture again with the identity that opens the picked side, or set the
/// kept identity aside when none does.
fn settle_identity(
    checkout: &Path,
    keys: &KeyStore,
    picked: &[u8],
) -> Result<Picked, ConflictError> {
    let kept = match keys.identity(checkout) {
        Ok(kept) => kept,
        Err(e) => {
            // Its file stays where it is: a rename over it would delete it.
            tracing::warn!(error = format!("{e:#}"), "a vault reads as closed");
            return Ok(Picked::Closed);
        }
    };
    if kept.as_ref().is_some_and(|id| opens(picked, id).is_some()) {
        return recapture(checkout, keys);
    }
    let old = keys.old_identity(checkout).map_err(ConflictError::Disk)?;
    if old.as_ref().is_some_and(|id| opens(picked, id).is_some()) {
        keys.take_back(checkout).map_err(ConflictError::Disk)?;
        return recapture(checkout, keys);
    }
    if kept.is_some() {
        keys.set_aside(checkout).map_err(ConflictError::Disk)?;
    }
    Ok(Picked::Closed)
}

/// Captures every entry again: a file that differs from its current version gets a new one.
fn recapture(checkout: &Path, keys: &KeyStore) -> Result<Picked, ConflictError> {
    let time = capture::now();
    let (_, outcomes) = capture::change(checkout, keys, |body| {
        let paths = capture::paths_in(body, None);
        let outcomes = paths
            .iter()
            .map(|p| capture::capture_one(body, checkout, p, &time));
        outcomes.collect::<Vec<Outcome>>()
    })
    .map_err(ConflictError::Body)?;
    let mut recaptured = 0;
    for outcome in outcomes {
        if let Outcome::Kept(Captured::Recorded { dropped }, _) = outcome {
            capture::add_dropped(checkout, dropped);
            recaptured += 1;
        }
    }
    Ok(Picked::Open { recaptured })
}

/// Whether git reports the vault file of `checkout` as unmerged.
pub(super) fn in_conflict(checkout: &Path) -> Result<bool, ConflictError> {
    let unmerged = ralphy_git_read::unmerged(checkout).map_err(ConflictError::Git)?;
    Ok(unmerged.iter().any(|path| path == FILE_NAME))
}

fn side_bytes(checkout: &Path, side: Side) -> Result<Vec<u8>, ConflictError> {
    ralphy_git_read::index_stage(checkout, FILE_NAME, side.stage()).map_err(ConflictError::Git)
}

/// The identity this host keeps for the vault, or the one it set aside.
fn known_identity(checkout: &Path, keys: &KeyStore) -> Result<Option<pq::Identity>, ConflictError> {
    match keys.open_identity(checkout).map_err(ConflictError::Disk)? {
        Some(identity) => Ok(Some(identity)),
        None => keys.old_identity(checkout).map_err(ConflictError::Disk),
    }
}

/// The body of the vault in `bytes`, when `identity` opens it.
fn opens(bytes: &[u8], identity: &pq::Identity) -> Option<Body> {
    match format::read_body(bytes, identity) {
        Ok(body) => Some(body),
        Err(e) => {
            tracing::debug!(error = %e, "an identity of this host does not open a side");
            None
        }
    }
}

fn disk(e: std::io::Error, path: &Path) -> ConflictError {
    ConflictError::Disk(anyhow::Error::new(e).context(format!("on {}", path.display())))
}
