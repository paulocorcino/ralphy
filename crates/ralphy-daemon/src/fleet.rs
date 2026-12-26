//! The federated repo view (docs/adr/0052 §5): every repo the local fleet knows
//! about, from this daemon and from each peer, in one list.
//!
//! The key is `<daemon_id>/<slug>`, NOT the slug. Two daemons may each have
//! `owner/repo` checked out at different paths in different environments; those
//! are two rows, and a slug-keyed map would silently let one overwrite the other.
//!
//! An unreachable peer is MARKED, never dropped: its last-known rows stay listed
//! with `peer_state` naming why they cannot be acted on. Removing them would make
//! a stopped WSL distro look like a machine that never had any repos.

use serde::Serialize;

use std::collections::BTreeMap;

use crate::peer::client::PeerStatus;
use crate::peer::PeerDescriptor;
use crate::registry::{RegistryStore, RepoEntry};

pub mod route;
pub mod watchsub;

pub(crate) use route::why_rejected;
pub use route::{peer_unreachable, route, unknown_daemon, Route};

#[cfg(test)]
mod tests;

/// The `peer_state` of a row this daemon owns. Not a [`PeerStatus`]: the local
/// daemon is not its own peer, and calling it "reachable" would invite the UI to
/// treat it like one.
pub const LOCAL_STATE: &str = "local";

/// One repo in the federated view, attributed to the daemon that registered it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FederatedRepo {
    /// `<daemon_id>/<slug>` — the identity of a row in the fleet.
    pub key: String,
    pub daemon_id: String,
    pub daemon_name: String,
    pub environment: String,
    /// The owning daemon's OS family (`std::env::consts::OS`), for the icon.
    /// Empty for a peer whose descriptor predates the field.
    pub os: String,
    /// [`LOCAL_STATE`], or the peer's liveness state.
    pub peer_state: String,
    /// The repo id: the key of the entry in its daemon's registry.
    pub id: String,
    /// What the operator calls the repo ([`crate::registry::project_name`]).
    /// Built here from `id` and `path`, so an older peer that serves no name
    /// still gets one.
    pub name: String,
    /// The project identity (ADR-0099): the entry's `project`, else its slug.
    pub project: String,
    pub path: String,
    /// Whether the path resolves to a directory. Read-time for a LOCAL row; for a
    /// peer row it is the peer's own answer, which is `false` while the peer is
    /// not reachable — this daemon never stats another environment's filesystem.
    pub reachable: bool,
    pub branch: Option<String>,
    /// Working-tree facts a PEER served about its own repo, carried through
    /// unread like `reachable`. `None` on a LOCAL row: `/api/repos` already
    /// derives them at read time (one `git` spawn each), and this fold stays
    /// spawn-free so `/api/fleet` never pays that a second time.
    pub dirty: Option<bool>,
    /// The peer's `origin` URL, or `None` when it reported none. `None` on a
    /// LOCAL row for the same reason as `dirty`.
    pub remote: Option<String>,
    /// The peer's own absolute native root, for "Copy full path": `path` is
    /// git's forward-slashed form. `None` on a LOCAL row (`/api/repos` serves
    /// it) and for a peer that predates the field.
    pub root: Option<String>,
    pub local: bool,
}

/// One repo as a PEER described it. The owning daemon derives these facts about
/// its own filesystem and serves them on `/api/repos`; this daemon carries them
/// through unread, because §1 forbids it from stat-ing another environment's
/// path to check.
///
/// Keeping `reachable` and `branch` here is the whole point of the type. Folding
/// a peer's answer down to `slug -> path` and re-deriving the rest locally is how
/// a peer repo whose directory is gone came to be listed as healthy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerRepoRow {
    pub path: String,
    /// The peer's own verdict on its own path — never this daemon's.
    pub reachable: bool,
    pub branch: Option<String>,
    /// The peer's own working-tree verdict; an older peer that serves neither
    /// field folds as clean and remoteless.
    pub dirty: bool,
    /// The peer's `origin` URL — what tells the workbench a peer repo is on
    /// GitHub. Without it every peer row rendered as "local only" (found live
    /// on a WSL peer whose repo had a github.com origin).
    pub remote: Option<String>,
    /// The peer's absolute native root; `None` for a peer that predates it.
    pub root: Option<String>,
    /// The peer's project identity; `None` for a peer that predates it.
    pub project: Option<String>,
    /// When the peer read the facts it served (RFC 3339 UTC); `None` for a
    /// peer that predates the field or a repo with no facts.
    pub read_at: Option<String>,
    /// `false` when the peer served its last facts because its read was late;
    /// `true` for a peer that predates the field.
    pub current: bool,
}

/// This daemon's OS family, as each local row and `/api/fleet` name it.
pub const THIS_OS: &str = std::env::consts::OS;

/// A peer's repos, keyed by slug, as last served by that peer.
pub type PeerRepoStore = BTreeMap<String, PeerRepoRow>;

/// Fold the local registry and every peer's into one federated list, sorted by
/// `(environment, daemon_id, slug)` so the order is stable across the arbitrary
/// order peers arrive in.
///
/// `local` is `(daemon_id, daemon_name, environment, store)`. Each peer entry is
/// `(descriptor, status, last-known store)`; a peer with no store contributes
/// zero rows but is never itself dropped from the caller's peer list.
///
/// Deterministic given the filesystem: the only reads are the local rows'
/// `reachable`/`branch`, the same read-time derivation `/api/repos` does. A peer
/// row is pure data — its path lives in another environment.
pub fn aggregate(
    local: (&str, &str, &str, &RegistryStore),
    peers: &[(&PeerDescriptor, &PeerStatus, Option<&PeerRepoStore>)],
) -> Vec<FederatedRepo> {
    let local_store = local.3;
    let mut rows: Vec<FederatedRepo> =
        local_store.read_entries(|slug, entry| local_row(local, slug, entry, entry.head_branch()));

    for (d, status, store) in peers {
        let Some(store) = store else { continue };
        // Both must hold. The peer's verdict is about its path; ours is about
        // whether that verdict is current — rows recalled from cache while the
        // peer is down describe a filesystem nobody can reach right now.
        let peer_live = matches!(status, PeerStatus::Reachable);
        rows.extend(store.iter().map(|(slug, row)| FederatedRepo {
            key: format!("{}/{}", d.daemon_id, slug),
            daemon_id: d.daemon_id.clone(),
            daemon_name: d.name.clone(),
            environment: d.environment.clone(),
            os: d.os.clone(),
            peer_state: status.state().to_owned(),
            id: slug.clone(),
            name: crate::registry::project_name(row.project.as_deref().unwrap_or(slug), &row.path),
            project: row.project.clone().unwrap_or_else(|| slug.clone()),
            path: row.path.clone(),
            reachable: peer_live && row.reachable,
            branch: row.branch.clone(),
            dirty: Some(row.dirty),
            remote: row.remote.clone(),
            root: row.root.clone(),
            local: false,
        }));
    }

    rows.sort_by(|a, b| {
        (&a.environment, &a.daemon_id, &a.id).cmp(&(&b.environment, &b.daemon_id, &b.id))
    });
    rows
}

/// The rows of this daemon's own repos, in key order, each with the branch
/// `branches` names for its slug. Runs no git: `/api/fleet` takes the branches
/// of the reads `/api/repos` keeps (#1261). `local` is as in [`aggregate`].
pub(crate) fn local_rows(
    local: (&str, &str, &str, &RegistryStore),
    branches: &BTreeMap<String, String>,
) -> Vec<FederatedRepo> {
    local
        .3
        .read_entries(|slug, entry| local_row(local, slug, entry, branches.get(slug).cloned()))
}

/// One row of this daemon's own repo `slug`.
fn local_row(
    (local_id, local_name, local_env, _): (&str, &str, &str, &RegistryStore),
    slug: &str,
    entry: &RepoEntry,
    branch: Option<String>,
) -> FederatedRepo {
    FederatedRepo {
        key: format!("{local_id}/{slug}"),
        daemon_id: local_id.to_owned(),
        daemon_name: local_name.to_owned(),
        environment: local_env.to_owned(),
        os: THIS_OS.to_owned(),
        peer_state: LOCAL_STATE.to_owned(),
        id: slug.to_owned(),
        name: entry.project_name(slug),
        project: entry.project_identity(slug).to_owned(),
        path: entry.path.clone(),
        reachable: entry.reachable(),
        branch,
        dirty: None,
        remote: None,
        root: None,
        local: true,
    }
}

/// Build a registry store from a peer's `/api/repos` answer — the JSON array of
/// `{id, path, …}` objects. Unknown fields are ignored, so a newer peer's
/// richer row still folds (the peer protocol version is the compatibility gate,
/// not the shape of this payload).
pub fn store_from_repos_json(body: &[u8]) -> Option<PeerRepoStore> {
    #[derive(serde::Deserialize)]
    struct Row {
        id: String,
        path: String,
        reachable: bool,
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        dirty: bool,
        #[serde(default)]
        remote: Option<String>,
        #[serde(default)]
        root: Option<String>,
        #[serde(default)]
        project: Option<String>,
        #[serde(default)]
        read_at: Option<String>,
        #[serde(default = "row_is_current")]
        current: bool,
    }
    fn row_is_current() -> bool {
        true
    }
    let rows: Vec<Row> = serde_json::from_slice(body).ok()?;
    Some(
        rows.into_iter()
            .map(|row| {
                (
                    row.id,
                    PeerRepoRow {
                        path: row.path,
                        reachable: row.reachable,
                        branch: row.branch,
                        dirty: row.dirty,
                        remote: row.remote,
                        root: row.root,
                        project: row.project,
                        read_at: row.read_at,
                        current: row.current,
                    },
                )
            })
            .collect(),
    )
}

/// Locate one repo in a peer-served registry while retaining the owning
/// daemon's reachability verdict. The local daemon must not stat a peer path.
pub fn repo_from_repos_json(
    body: &[u8],
    slug: &str,
) -> serde_json::Result<Option<PeerRepoLocation>> {
    #[derive(serde::Deserialize)]
    struct Row {
        id: String,
        path: String,
        reachable: bool,
    }
    let rows: Vec<Row> = serde_json::from_slice(body)?;
    Ok(rows.into_iter().find_map(|row| {
        (row.id == slug).then_some(PeerRepoLocation {
            path: row.path,
            reachable: row.reachable,
        })
    }))
}

#[derive(Debug)]
pub struct PeerRepoLocation {
    pub path: String,
    pub reachable: bool,
}
