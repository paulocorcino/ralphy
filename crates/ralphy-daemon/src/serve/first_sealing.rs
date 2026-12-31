//! The first sealing at the start of the daemon (ADR-0109 D6), and its wait while an update can
//! still go back to a binary that cannot read a sealed secret (ADR-0056 §13).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;

use crate::{auth, sealed, update_record};

/// How often a sealing that waits looks at the update record.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// What the first sealing of a store works on.
#[derive(Clone)]
pub(super) struct ToSeal {
    pub(super) store: PathBuf,
    pub(super) in_settings: Vec<sealed::TokenInSettings>,
    pub(super) peer_stores: Vec<PathBuf>,
    /// Whether the sealing waits for an update, or runs since its end. It stays true after an
    /// update that went back: this daemon then seals nothing.
    pub(super) late: Arc<AtomicBool>,
}

impl ToSeal {
    /// The work on `store`; `None` with no store.
    pub(super) fn of(
        store: Option<&Path>,
        in_settings: Vec<sealed::TokenInSettings>,
        peer_stores: &[PathBuf],
    ) -> Option<ToSeal> {
        Some(ToSeal {
            store: store?.to_owned(),
            in_settings,
            peer_stores: peer_stores.to_owned(),
            late: Arc::default(),
        })
    }

    pub(super) fn is_late(&self) -> bool {
        self.late.load(Ordering::SeqCst)
    }
}

/// The token the daemon starts with. The first sealing runs before this first read of a login
/// secret, because it writes each one again. With an update in progress it runs later, and
/// keeps the value of each secret, so the token read here stays correct.
pub(super) fn seal_then_read_token(
    to_seal: Option<&ToSeal>,
    addr: SocketAddr,
    env_token: Option<String>,
) -> Result<Option<String>> {
    if let Some(to_seal) = to_seal {
        let store = &to_seal.store;
        if update_record::in_progress_in(store) {
            tracing::info!("the first sealing waits for the end of the update");
            to_seal.late.store(true, Ordering::SeqCst);
            tokio::spawn(seal_after_the_update(to_seal.clone()));
        } else {
            prepare_store(store, &to_seal.in_settings, &to_seal.peer_stores);
        }
    }
    auth::token_at_boot(addr.ip(), env_token)
}

async fn seal_after_the_update(to_seal: ToSeal) {
    let ToSeal {
        store,
        in_settings,
        peer_stores,
        late,
    } = to_seal;
    while update_record::in_progress_in(&store) {
        tokio::time::sleep(LOOK_EVERY).await;
    }
    // This daemon is the one that the old binary replaces, and that binary reads no seal.
    if update_record::went_back_in(&store) {
        tracing::info!("no sealing: the update went back");
        return;
    }
    let sealing =
        tokio::task::spawn_blocking(move || prepare_store(&store, &in_settings, &peer_stores));
    if let Err(e) = sealing.await {
        tracing::warn!(error = %e, "the first sealing did not complete; the next start tries it");
    }
    late.store(false, Ordering::SeqCst);
}

/// The Windows account can only protect a store key when its Ralphy is known before the sealing.
pub(crate) fn prepare_store(
    store: &Path,
    in_settings: &[sealed::TokenInSettings],
    peer_stores: &[PathBuf],
) {
    if let Some(peer_store) = peer_stores.first() {
        keep_windows_folder(store, peer_store);
    }
    seal_store(store, in_settings);
}

/// In WSL, the store key can be protected by the Windows account, whose Ralphy is found through
/// the first peer store. A failure leaves the folder that was kept before.
fn keep_windows_folder(store: &Path, peer_store: &Path) {
    if let Err(e) = sealed::keep_windows_folder(store, peer_store) {
        tracing::warn!(error = %format!("{e:#}"), "the folder of Ralphy on Windows is not kept");
    }
}

/// Run what is left of the first sealing. A failure never stops the daemon here: the login
/// policy, computed next, decides whether it can start without the secret.
fn seal_store(store: &Path, in_settings: &[sealed::TokenInSettings]) {
    let first = sealed::first_sealing(store, in_settings);
    sealed::keep_standing(store, &first);
    let sealed::FirstSealing {
        level,
        closed,
        undone,
    } = first;
    match level {
        Ok(level) => tracing::debug!(?level, "the store key opens"),
        Err(e) => tracing::warn!(error = %e, "the secrets of this store cannot be sealed"),
    }
    for error in closed {
        tracing::warn!(%error, "a secret is not sealed yet; the next start tries again");
    }
    for error in undone {
        let error = format!("{error:#}");
        tracing::warn!(
            error,
            "a step of the first sealing failed; the next start tries again"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_record::{Before, UpdateRecord, UpdateResult, Writer};

    #[tokio::test]
    async fn a_daemon_whose_update_went_back_seals_nothing() {
        for (healthy, sealed) in [(false, false), (true, true)] {
            let store = tempfile::tempdir().expect("a store");
            let token = auth::token_path_in(store.path());
            auth::save_token_to("plain", &token).expect("the token");
            let record = UpdateRecord {
                expected: "rc.30".to_owned(),
                before: Before {
                    program: None,
                    args: Vec::new(),
                    autostart: false,
                },
                writer: Writer::this_process(),
                in_place: true,
                result: Some(UpdateResult { healthy, why: None }),
            };
            record.write_in(store.path()).expect("the record");
            let to_seal = ToSeal::of(Some(store.path()), Vec::new(), &[]).expect("a store");
            to_seal.late.store(true, Ordering::SeqCst);
            seal_after_the_update(to_seal.clone()).await;
            assert_eq!(
                to_seal.is_late(),
                !healthy,
                "it can end only after the sealing"
            );
            let text = std::fs::read(&token).expect("the token");
            assert_eq!(text.starts_with(b"RALPHY-SEALED"), sealed, "{healthy}");
        }
    }
}
