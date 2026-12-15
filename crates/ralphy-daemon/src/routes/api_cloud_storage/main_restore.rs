//! The writes a main daemon relays to this daemon, its peer, for a restore its operator
//! started (ADR-0072 D8 and ADR-0103 D12, amendments 2026-12-14):
//! `POST /api/cloud-storage/main/install` and `POST /api/cloud-storage/main/restore-entry`.
//! Each takes only the bearer of a daemon, and `peer_write_refusal` decides how far the relay
//! grant it presents reaches.

use std::path::{Path, PathBuf};

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::main_side::MainSide;
use super::restore::{copy_not_done, not_installed, InstallReply, RestoreEntryReply, RestorePaths};
use crate::routes::{blocking_read, request_may_carry_a_secret};
use crate::vault::{
    self, CopyError, EntryContent, Existing, GivenVersion, InstallError, PeerWrite,
};
use crate::DaemonFailure;

/// The largest body of `POST /api/cloud-storage/main/install` (ADR-0072 D11): the largest
/// sealed vault file in base64, and names.
pub(super) fn install_body_max_bytes() -> usize {
    in_base64(vault::SEALED_VAULT_LIMIT) + 64 * 1024
}

/// The largest body of `POST /api/cloud-storage/main/restore-entry` (ADR-0072 D11): an entry
/// at its size limit in base64, and names.
pub(super) fn entry_body_max_bytes() -> usize {
    in_base64(vault::ENTRY_LIMIT) + 8 * 1024
}

fn in_base64(size: u64) -> usize {
    usize::try_from(size.div_ceil(3) * 4).unwrap_or(usize::MAX)
}

/// The body of `POST /api/cloud-storage/main/install`.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct MainInstallBody {
    pub(super) repo: String,
    pub(super) version: String,
    /// When the version was made, RFC 3339.
    pub(super) created: String,
    /// The vault, in base64.
    pub(super) bytes: String,
}

/// The body of `POST /api/cloud-storage/main/restore-entry`.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct MainEntryBody {
    pub(super) repo: String,
    pub(super) entry: String,
    /// The content of the entry, in base64.
    pub(super) content: String,
    #[serde(default)]
    pub(super) overwrite: bool,
    #[serde(default)]
    pub(super) executable: bool,
}

/// Why a peer write did nothing.
enum NotWritten {
    /// The access rule refused the caller, for this failure.
    Refused(DaemonFailure),
    Install(InstallError),
    Copy(CopyError),
}

impl NotWritten {
    fn status(&self) -> Response {
        match self {
            NotWritten::Refused(failure) => refusal_status(*failure).into_response(),
            NotWritten::Install(e) => not_installed(e),
            NotWritten::Copy(e) => copy_not_done(e),
        }
    }
}

/// The status of a refused peer write: 426 for a secret on a request that may have crossed a
/// network in clear text, else 403.
fn refusal_status(failure: DaemonFailure) -> StatusCode {
    if failure == DaemonFailure::VaultSecretInClear {
        StatusCode::UPGRADE_REQUIRED
    } else {
        StatusCode::FORBIDDEN
    }
}

/// What a peer write reads of its request, off the runtime.
struct Presented {
    grant: Option<Vec<u8>>,
    secret_ok: bool,
    store: PathBuf,
}

impl Presented {
    fn of(headers: &HeaderMap, paths: &RestorePaths) -> Presented {
        Presented {
            grant: headers
                .get(vault::GRANT_HEADER)
                .map(|value| value.as_bytes().to_vec()),
            secret_ok: request_may_carry_a_secret(headers),
            store: paths.store.clone(),
        }
    }

    /// Whether the access rule lets `write` into `checkout` run.
    fn allows(&self, write: PeerWrite, checkout: &Path) -> Result<(), NotWritten> {
        let granted = self
            .grant
            .as_deref()
            .is_some_and(|grant| vault::grant_holds(&self.store, grant, checkout));
        match vault::peer_write_refusal(write, granted, self.secret_ok) {
            Some(failure) => {
                tracing::info!(?failure, "a main daemon's write was refused");
                Err(NotWritten::Refused(failure))
            }
            None => Ok(()),
        }
    }
}

fn decoded(base64: &str) -> Option<Vec<u8>> {
    match data_encoding::BASE64.decode(base64.as_bytes()) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            tracing::info!(error = %e, "a main daemon sent bytes that are not base64");
            None
        }
    }
}

fn stopped() -> Response {
    tracing::warn!("a write of a main daemon stopped");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// `POST /api/cloud-storage/main/install {"repo", "version", "created", "bytes"}`: the bytes
/// written as the vault of the project's checkout, with the dated backup of the vault there.
/// A vault there is replaced only with a grant of its checkout; with no vault there, a vault
/// that appears before the write is not replaced, and the answer is 412.
pub(crate) async fn install_route(
    m: MainSide,
    paths: RestorePaths,
    headers: HeaderMap,
    body: MainInstallBody,
) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (Some(bytes), Ok(created)) = (decoded(&body.bytes), body.created.parse()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let presented = Presented::of(&headers, &paths);
    let installed = blocking_read(move || {
        let checkout =
            vault::checkout_of(&paths.registry_path, &body.repo).map_err(NotWritten::Copy)?;
        let vault_there = checkout.join(vault::FILE_NAME).symlink_metadata().is_ok();
        presented.allows(PeerWrite::Install { vault_there }, &checkout)?;
        let given = GivenVersion {
            version: &body.version,
            created,
            bytes: &bytes,
        };
        let existing = if vault_there {
            Existing::Replace
        } else {
            Existing::Refuse
        };
        let now = jiff::Timestamp::now();
        vault::install_bytes(&checkout, &paths.store, &given, existing, now)
            .map_err(NotWritten::Install)
    })
    .await;
    match installed {
        Some(Ok(done)) => Json(InstallReply::of(done)).into_response(),
        Some(Err(not)) => not.status(),
        None => stopped(),
    }
}

/// `POST /api/cloud-storage/main/restore-entry {"repo", "entry", "content", "overwrite"?,
/// "executable"?}`: the content written as the entry's file in the project's checkout. It needs
/// a grant of that checkout, and a request that may carry a secret.
pub(crate) async fn restore_entry_route(
    m: MainSide,
    paths: RestorePaths,
    headers: HeaderMap,
    body: MainEntryBody,
) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(content) = decoded(&body.content) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let presented = Presented::of(&headers, &paths);
    let target = body.entry.clone();
    let restored = blocking_read(move || {
        let checkout =
            vault::checkout_of(&paths.registry_path, &body.repo).map_err(NotWritten::Copy)?;
        presented.allows(PeerWrite::RestoreEntry, &checkout)?;
        let entry = EntryContent {
            path: body.entry,
            content,
            executable: body.executable,
        };
        vault::write_entry(&checkout, &entry, body.overwrite).map_err(NotWritten::Copy)
    })
    .await;
    match restored {
        Some(Ok(done)) => Json(RestoreEntryReply::of(done, target)).into_response(),
        Some(Err(not)) => not.status(),
        None => stopped(),
    }
}

#[cfg(test)]
mod tests;
