//! This daemon's peers at start: the announced descriptor, the keepalives and
//! the tunnels.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::watch;

use crate::{auth, autostart, identity, peer, sealed};

/// Start the tasks that hold the peers: the WSL keepalives, the tunnels and what
/// is left of a replacement of the peer key. Each one starts a child process.
pub(super) fn spawn_peer_tasks(peers_dir: PathBuf, self_id: Option<String>, port: u16) {
    // Hold every nudgeable peer's distro open from the start (ADR-0052 §4
    // amendment): a WSL peer whose keepalive died with the previous daemon
    // would otherwise stay `asleep` until a chip is clicked. Windows only —
    // the handle is a `wsl.exe`. The store is read fresh, the same way the
    // fleet route reads it.
    if cfg!(windows) {
        tokio::spawn(wake_fleet_at_start(peers_dir.clone(), self_id.clone()));
    }
    if let Some(store) = peers_dir.parent() {
        if cfg!(windows) {
            offer_own_binary(store);
        }
        peer::renew::start(store.to_owned());
        peer::key_replacement::start(store.to_owned());
    }
    // Open every peer tunnel from the start (ADR-0067 §2), on every OS.
    tokio::spawn(hold_tunnels_at_start(peers_dir, self_id, port));
}

/// Write where this binary is, for the daemons in WSL whose store key it protects (ADR-0109 D4
/// item 3). An update can move it, so each start writes it.
fn offer_own_binary(store: &std::path::Path) {
    let offered = std::env::current_exe()
        .map_err(anyhow::Error::from)
        .and_then(|own| sealed::offer_windows_binary(store, &own));
    if let Err(e) = offered {
        let error = format!("{e:#}");
        tracing::warn!(
            error,
            "a daemon in WSL cannot find this Ralphy to protect its secrets"
        );
    }
}

/// Open a keepalive for every announced peer that can be nudged, skipping this
/// daemon's own descriptor (a WSL daemon writes into the same store). Failures
/// are logged per peer: a distro that no longer exists must not keep the others
/// asleep, and none of this may abort a listener that is already serving.
async fn wake_fleet_at_start(peers_dir: PathBuf, self_id: Option<String>) {
    let (descriptors, _rejects) = peer::read_peer_store(peers_dir).await;
    for d in descriptors {
        if self_id.as_deref() == Some(d.daemon_id.as_str()) {
            continue;
        }
        let Some(spec) = d.nudge.clone() else {
            continue;
        };
        if let Err(e) = crate::routes::hold_awake(spec).await {
            tracing::warn!(
                peer = %d.environment,
                error = %e,
                "could not hold the peer's distro awake"
            );
        }
    }
}

/// Ensure every peer tunnel once at start, off the reactor. Nothing here may
/// abort a listener that is already serving.
async fn hold_tunnels_at_start(peers_dir: PathBuf, self_id: Option<String>, port: u16) {
    let (descriptors, _rejects) = peer::read_peer_store(peers_dir).await;
    let held = tokio::task::spawn_blocking(move || {
        let me = peer::client::SelfRef {
            port,
            daemon_id: self_id.as_deref().unwrap_or(""),
        };
        let tunnels = peer::tunnel::tunnels();
        let opened = auth::store_dir().and_then(|store| tunnels.open_peer_key(&store));
        if let Err(e) = opened {
            tracing::warn!(error = %format!("{e:#}"), "could not open the peer key");
        }
        tunnels.ensure_all(&descriptors, me);
    })
    .await;
    if let Err(e) = held {
        tracing::warn!(error = %e, "opening the peer tunnels did not complete");
    }
}

/// Announce this daemon again into `stores` each time its identity or its token changes, with
/// the address of the start and the token of now, until the identity is dropped.
pub(super) fn spawn_reannounce(
    identity: &identity::LiveIdentity,
    stores: Vec<PathBuf>,
    addr: SocketAddr,
    auth: Arc<auth::AuthState>,
) {
    let mut names = identity.subscribe();
    let mut tokens = auth.token_changes();
    tokio::spawn(async move {
        while one_changed(&mut names, &mut tokens).await {
            let current = names.borrow_and_update().clone();
            let (stores, auth) = (stores.clone(), Arc::clone(&auth));
            let announced = tokio::task::spawn_blocking(move || {
                announce_peer(&stores, current.as_ref(), addr, auth.token_now());
            })
            .await;
            if let Err(e) = announced {
                tracing::warn!(error = %e, "announcing this daemon again did not complete");
            }
        }
    });
}

/// Wait until the identity or the token changes; `false` once one of them is dropped.
async fn one_changed(
    names: &mut watch::Receiver<Option<identity::Identity>>,
    tokens: &mut watch::Receiver<()>,
) -> bool {
    tokio::select! {
        changed = names.changed() => changed.is_ok(),
        changed = tokens.changed() => changed.is_ok(),
    }
}

/// Build the descriptor this daemon announces. Pure: every input is a
/// parameter, so the three branches a live boot cannot easily exercise
/// (un-baptized, no WSL, an existing vs a freshly minted token) are unit-tested.
///
/// The announced address is always loopback: the peer transport is loopback-only
/// (ADR-0052 §2), and WSL2's `localhostForwarding` relay is what carries it
/// across the boundary.
pub(crate) fn announced_descriptor(
    id: &identity::Identity,
    port: u16,
    wsl_distro: Option<&str>,
    token: String,
) -> peer::PeerDescriptor {
    peer::PeerDescriptor {
        daemon_id: id.id.to_string(),
        name: id.name.clone(),
        avatar: id.avatar.clone(),
        address: Ipv4Addr::LOCALHOST.to_string(),
        port,
        environment: peer::environment_label(
            wsl_distro,
            std::env::consts::OS,
            wsl_distro
                .is_none()
                .then(peer::system_release)
                .flatten()
                .as_deref(),
        ),
        os: std::env::consts::OS.to_owned(),
        token,
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        // Only a daemon inside WSL can be woken by `wsl.exe`, so only it
        // advertises how.
        nudge: wsl_distro.map(|distro| peer::NudgeSpec {
            distro: distro.to_owned(),
            unit: autostart::UNIT_NAME.to_owned(),
        }),
    }
}

/// Write this daemon's peer descriptor into every store in `stores` (ADR-0052
/// §3). Each daemon announces its OWN token — there is no shared secret, so
/// rotating one daemon's token revokes exactly that one peer.
///
/// `token` is the ALREADY-RESOLVED effective token; one is minted here only when
/// there is none, so announcing never displaces an env credential nor changes
/// the bind policy. An un-baptized daemon has no identity to announce and is
/// skipped with a warning naming the command that fixes it.
pub(crate) fn announce_peer(
    stores: &[PathBuf],
    id: Option<&identity::Identity>,
    addr: SocketAddr,
    token: Option<String>,
) {
    // A daemon that does not listen on loopback cannot be reached by a peer, and
    // announcing `127.0.0.1` for it would produce a descriptor that dials a port
    // nothing answers — an `Unreachable` that never says the descriptor is wrong.
    // Peers reach each other over loopback only: ADR-0052 §2.
    if !addr.ip().is_loopback() && !addr.ip().is_unspecified() {
        tracing::warn!(
            bind = %addr.ip(),
            "--peer-store is ignored: this daemon does not listen on 127.0.0.1, and \
             other daemons can reach it only there"
        );
        return;
    }
    let Some(id) = id else {
        tracing::warn!(
            "--peer-store is ignored: this daemon has no name yet — run \
             `ralphy daemon setup`, then restart the daemon"
        );
        return;
    };
    let token = match token {
        Some(token) if !token.is_empty() => token,
        // No credential yet: mint the daemon's one and only token now. On a
        // loopback bind this changes no policy (`AuthPolicy::for_bind`), and the
        // peer needs SOMETHING to present.
        _ => match auth::token_path().and_then(|p| auth::ensure_token_at(&p)) {
            Ok((token, _minted)) => token,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "--peer-store is ignored: could not read this daemon's access token"
                );
                return;
            }
        },
    };
    let distro = std::env::var("WSL_DISTRO_NAME")
        .ok()
        .filter(|d| !d.is_empty());
    let descriptor = announced_descriptor(id, addr.port(), distro.as_deref(), token);
    for store in stores {
        match peer::write_descriptor(store, &descriptor) {
            Ok(path) => tracing::info!(path = %path.display(), "announced this daemon as a peer"),
            Err(e) => {
                tracing::warn!(
                    store = %store.display(),
                    error = %e,
                    "could not announce into this peer store"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::cookie::LoginId;
    use crate::epoch::SessionEpoch;
    use crate::routes::replace_token::replace;
    use crate::totp;

    /// The descriptor in `store` that `wanted` accepts; panics after 2 s.
    async fn announced_when(
        store: &std::path::Path,
        wanted: impl Fn(&peer::PeerDescriptor) -> bool,
    ) -> peer::PeerDescriptor {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            let (descriptors, _rejects) = peer::read_peer_store(store.join("peers")).await;
            if let Some(d) = descriptors.into_iter().find(&wanted) {
                return d;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the descriptor is not announced within 2 s"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A daemon with the login on, after the first sealing, that announces itself into the
    /// second folder.
    fn announcing(root: &std::path::Path) -> (Arc<auth::AuthState>, identity::LiveIdentity) {
        let dir = root.join("own");
        auth::save_token_to("old", &auth::token_path_in(&dir)).unwrap();
        totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(&dir)).unwrap();
        auth::set_require_login_in(&dir, true).unwrap();
        assert!(sealed::first_sealing(&dir, &[]).closed.is_empty());
        let toml = dir.join("daemon.toml");
        let id = identity::baptize(&toml, "anvil".into(), "🐙".into()).unwrap();
        let live = identity::LiveIdentity::new(Some(id), toml);
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 7261));
        let epoch = SessionEpoch::in_memory_detached();
        let auth = auth::AuthState::boot_in(&dir, addr, None, epoch, (&[], None)).unwrap();
        spawn_reannounce(&live, vec![root.join("other")], addr, Arc::clone(&auth));
        (auth, live)
    }

    #[test]
    fn a_start_on_windows_writes_where_its_binary_is() {
        let store = tempfile::tempdir().unwrap();
        offer_own_binary(store.path());
        let file = std::fs::read_to_string(store.path().join("peers/windows-binary")).unwrap();
        let own = std::env::current_exe().unwrap();
        assert_eq!(file, format!("{}\n", own.display()));
    }

    #[tokio::test]
    async fn the_new_token_is_announced_at_once() {
        let root = tempfile::tempdir().unwrap();
        let (auth, _live) = announcing(root.path());
        assert!(replace(&auth, LoginId::mint()).is_some());
        let token = auth::load_token_from(&auth::token_path_in(&root.path().join("own")));
        let token = token.unwrap().expect("a token");
        assert_ne!(token, "old");
        announced_when(&root.path().join("other"), |d| d.token == token).await;
    }

    #[tokio::test]
    async fn a_token_of_the_security_dialog_is_announced() {
        let root = tempfile::tempdir().unwrap();
        let (auth, _live) = announcing(root.path());
        let dir = root.path().join("own");
        auth::save_token_to("from the dialog", &auth::token_path_in(&dir)).unwrap();
        auth.rebuild_in(&dir).unwrap();
        announced_when(&root.path().join("other"), |d| d.token == "from the dialog").await;
    }

    #[tokio::test]
    async fn a_rename_is_announced_to_the_peer_stores() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.toml");
        let store = dir.path().join("store");
        let before = identity::baptize(&path, "anvil".into(), "🐙".into()).unwrap();
        let live = identity::LiveIdentity::new(Some(before.clone()), path);
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 7261));
        let policy = auth::AuthPolicy::Bearer("tok".into());
        let auth = auth::AuthState::fixed(policy, SessionEpoch::in_memory_detached());
        spawn_reannounce(&live, vec![store.clone()], addr, auth);

        live.rename("forge".into(), "🐺".into()).unwrap();

        let announced = announced_when(&store, |d| d.name == "forge").await;
        assert_eq!(announced.token, "tok");
        assert_eq!(
            announced.daemon_id,
            before.id.to_string(),
            "the same daemon id"
        );
        assert_eq!(announced.port, 7261);
    }
}
