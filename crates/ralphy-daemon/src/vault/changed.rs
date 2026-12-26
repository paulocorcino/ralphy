//! A vault file that changed or went away outside the daemon (ADR-0092 D2c): the file on the
//! disk and the copy this daemon last wrote are the two sides, and the operator picks one.
//! A deleted vault file is put back from the kept copy.

use std::path::Path;

use super::body::Body;
use super::capture::{self, BodyError};
use super::format;
use super::keystore::KeyStore;
use super::verbs::read_optional;
use super::FILE_NAME;

/// One side of a vault file that changed outside the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeptSide {
    /// The file at the root of the checkout.
    Disk,
    /// The copy this daemon last wrote.
    Saved,
}

impl KeptSide {
    pub(crate) const BOTH: [KeptSide; 2] = [KeptSide::Disk, KeptSide::Saved];

    /// The name of the side in a verb's payload and reply.
    pub(crate) fn name(self) -> &'static str {
        match self {
            KeptSide::Disk => "disk",
            KeptSide::Saved => "saved",
        }
    }

    /// The side called `name`, or `None` for any other word.
    pub(crate) fn of(name: &str) -> Option<KeptSide> {
        KeptSide::BOTH.into_iter().find(|side| side.name() == name)
    }
}

/// One side as the operator sees it: when its file was last written, and how many entries
/// and secrets it holds when the identity of the vault opens it. Never a value (D14).
pub(crate) struct SideView {
    pub(crate) side: KeptSide,
    pub(crate) modified: Option<jiff::Timestamp>,
    pub(crate) counts: Option<Counts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) entries: usize,
    pub(crate) secrets: usize,
}

/// The two sides, or `None` when the vault file is the one this daemon last wrote.
pub(crate) fn sides(checkout: &Path, keys: &KeyStore) -> Result<Option<Vec<SideView>>, BodyError> {
    match capture::read_checked(checkout, keys) {
        Err(BodyError::Changed | BodyError::Gone) => {}
        Ok(_) | Err(BodyError::Missing) => return Ok(None),
        Err(e) => return Err(e),
    }
    let identity = keys.open_identity(checkout).map_err(BodyError::Disk)?;
    let last = keys.last_path(checkout).map_err(BodyError::Disk)?;
    let mut views = Vec::new();
    for side in KeptSide::BOTH {
        let path = match side {
            KeptSide::Disk => checkout.join(FILE_NAME),
            KeptSide::Saved => last.clone(),
        };
        let bytes = read_optional(&path).map_err(BodyError::Disk)?;
        let body = bytes.zip(identity.as_ref());
        let body = body.and_then(|(bytes, id)| opens(&bytes, id));
        views.push(SideView {
            side,
            modified: modified(&path),
            counts: body.map(|body| Counts {
                entries: body.entries.len(),
                secrets: body.secrets.len(),
            }),
        });
    }
    Ok(Some(views))
}

/// Keeps `side`: the file on the disk becomes the kept copy, or the kept copy is written back
/// at the root. `false` when the saved side was picked and no copy is kept.
pub(crate) fn pick(checkout: &Path, keys: &KeyStore, side: KeptSide) -> anyhow::Result<bool> {
    let picked = match side {
        KeptSide::Disk => capture::keep_root(checkout, keys).map(|()| true),
        KeptSide::Saved => capture::put_back(checkout, keys),
    }?;
    tracing::info!(
        side = side.name(),
        picked,
        "a side of a vault changed outside was picked"
    );
    Ok(picked)
}

/// The time the file at `path` was last written; `None` when it is not there.
fn modified(path: &Path) -> Option<jiff::Timestamp> {
    let time = std::fs::metadata(path).and_then(|meta| meta.modified());
    match time.map(jiff::Timestamp::try_from) {
        Ok(Ok(time)) => Some(time),
        Ok(Err(e)) => {
            tracing::debug!(error = %e, "the time of {} is out of range", path.display());
            None
        }
        Err(e) => {
            tracing::debug!(error = %e, "the time of {} could not be read", path.display());
            None
        }
    }
}

/// The body of the vault in `bytes`, when `identity` opens it.
fn opens(bytes: &[u8], identity: &age::pq::Identity) -> Option<Body> {
    match format::read_body(bytes, identity) {
        Ok(body) => Some(body),
        Err(e) => {
            tracing::debug!(error = %e, "the identity of the vault does not open a side");
            None
        }
    }
}
