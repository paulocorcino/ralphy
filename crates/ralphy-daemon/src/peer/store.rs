//! The peer store: reading the descriptors of `<store>/peers`, and writing one.
//!
//! The fold is a pure function over `(file_name, file_text)` pairs so the degradation rules
//! (malformed, incompatible, duplicate) are testable without touching a disk; [`read_store`]
//! is the thin I/O shell around it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::sealed::KEPT;

use super::{token, PeerDescriptor, TunnelSpec, PEER_PROTOCOL_VERSION};

/// Why one descriptor record was not usable. Degradation is per-record: a
/// rejection never removes an accepted peer, and never fails the fold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerReject {
    Malformed {
        file: String,
        why: String,
    },
    IncompatibleVersion {
        file: String,
        daemon_id: String,
        environment: String,
        theirs: u32,
    },
    DuplicateIdentity {
        file: String,
        daemon_id: String,
    },
    /// The store directory, or one of its entries, exists but cannot be read
    /// (ADR-0070 D4: a store the daemon cannot read is a failure, never "no
    /// peers").
    Unreadable {
        path: String,
        why: String,
    },
    /// The access token of a peer with a tunnel does not open. `host` is the peer with an empty
    /// token, and `why` says what the operator does.
    ClosedToken {
        file: String,
        host: Box<PeerDescriptor>,
        why: String,
    },
}

impl PeerReject {
    /// The file this rejection is about — the operator's handle on it.
    pub fn file(&self) -> &str {
        match self {
            PeerReject::Malformed { file, .. }
            | PeerReject::IncompatibleVersion { file, .. }
            | PeerReject::DuplicateIdentity { file, .. }
            | PeerReject::ClosedToken { file, .. } => file,
            PeerReject::Unreadable { path, .. } => path,
        }
    }

    /// Operator-facing sentences naming the file and the reason. The workbench
    /// shows them as they are, so they follow ADR-0065 (#432).
    pub fn why(&self) -> String {
        match self {
            PeerReject::Malformed { file, why } => {
                format!("{file} is not a peer descriptor: {why}.")
            }
            PeerReject::IncompatibleVersion { file, theirs, .. } => format!(
                "{file} speaks peer protocol {theirs}, and this daemon speaks \
                 {PEER_PROTOCOL_VERSION}. Upgrade the older Ralphy."
            ),
            PeerReject::DuplicateIdentity { file, daemon_id } => {
                format!(
                    "{file} announces daemon {daemon_id} again. \
                     An earlier file already announced it."
                )
            }
            PeerReject::Unreadable { path, why } => {
                format!("The peer store {path} cannot be read: {why}.")
            }
            PeerReject::ClosedToken { why, .. } => why.clone(),
        }
    }

    /// Return the environment and version for an incompatible daemon identity.
    pub fn version_mismatch_for(&self, daemon_id: &str) -> Option<(&str, u32)> {
        match self {
            PeerReject::IncompatibleVersion {
                daemon_id: rejected_id,
                environment,
                theirs,
                ..
            } if rejected_id == daemon_id => Some((environment, *theirs)),
            PeerReject::Malformed { .. }
            | PeerReject::IncompatibleVersion { .. }
            | PeerReject::DuplicateIdentity { .. }
            | PeerReject::Unreadable { .. }
            | PeerReject::ClosedToken { .. } => None,
        }
    }
}

/// Whether the protocol version saved in a descriptor refuses it.
///
/// A self-announced descriptor is rewritten at each start of its daemon, so
/// its version is current. A tunnel descriptor keeps the version read at
/// `host add`, and the host can be upgraded after it: the handshake checks it
/// on connect (ADR-0052 §3), and the host stays in the list to be upgraded or
/// removed.
fn saved_version_refused(d: &PeerDescriptor) -> bool {
    d.tunnel.is_none() && d.protocol_version != PEER_PROTOCOL_VERSION
}

/// Fold `(file_name, file_text)` records — caller-sorted by file name — into the
/// usable peers plus the per-record rejections. Pure: no I/O, so every
/// degradation rule is unit-testable.
///
/// The FIRST record claiming a `daemon_id` wins; every later one is rejected
/// without disturbing the accepted list.
pub fn fold(records: &[(String, String)]) -> (Vec<PeerDescriptor>, Vec<PeerReject>) {
    fold_with(records, |_file, _text, d| Ok(d))
}

/// [`fold`], where `complete` gives an accepted record the part that is not in its text.
fn fold_with(
    records: &[(String, String)],
    complete: impl Fn(&str, &str, PeerDescriptor) -> Result<PeerDescriptor, PeerReject>,
) -> (Vec<PeerDescriptor>, Vec<PeerReject>) {
    let mut accepted: Vec<PeerDescriptor> = Vec::new();
    let mut rejected: Vec<PeerReject> = Vec::new();
    for (file, text) in records {
        let d = match read_record(file, text) {
            Ok(d) => d,
            Err(reject) => {
                rejected.push(reject);
                continue;
            }
        };
        if accepted.iter().any(|a| a.daemon_id == d.daemon_id) {
            rejected.push(PeerReject::DuplicateIdentity {
                file: file.clone(),
                daemon_id: d.daemon_id,
            });
            continue;
        }
        match complete(file, text, d) {
            Ok(d) => accepted.push(d),
            Err(reject) => rejected.push(reject),
        }
    }
    (accepted, rejected)
}

/// One record as a descriptor, or the reason it is refused on its own,
/// before it is compared with the other records.
fn read_record(file: &str, text: &str) -> Result<PeerDescriptor, PeerReject> {
    let d: PeerDescriptor = toml::from_str(text).map_err(|e| PeerReject::Malformed {
        file: file.to_owned(),
        // The whole error quotes the line, and the line can hold the token.
        why: e.message().to_owned(),
    })?;
    if saved_version_refused(&d) {
        return Err(PeerReject::IncompatibleVersion {
            file: file.to_owned(),
            daemon_id: d.daemon_id,
            environment: d.environment,
            theirs: d.protocol_version,
        });
    }
    if let Some(why) = d.tunnel.as_ref().and_then(|t| tunnel_flaw(t, d.port)) {
        return Err(PeerReject::Malformed {
            file: file.to_owned(),
            why,
        });
    }
    if d.tunnel.is_none() && d.token.is_empty() {
        return Err(PeerReject::Malformed {
            file: file.to_owned(),
            why: "it has no access token".to_owned(),
        });
    }
    Ok(d)
}

/// `d`, the descriptor `text` in `file` of `store`, with its access token when a tunnel makes
/// it a sealed secret, and with the mark of the peer key in place of the path of its file.
fn with_token(
    store: &Path,
    file: &str,
    text: &str,
    mut d: PeerDescriptor,
) -> Result<PeerDescriptor, PeerReject> {
    if d.tunnel.is_none() {
        return Ok(d);
    }
    d.token.clear();
    if let Some(tunnel) = d.tunnel.as_mut() {
        tunnel.mark_peer_key(store);
    }
    let place = token::place(id_of(file));
    let why = match place.open(store, text, |token| Some(token.to_owned())) {
        Ok(Some(token)) => return Ok(PeerDescriptor { token, ..d }),
        Ok(None) => "The access token of this host is not in the Ralphy store. \
                     Add the host again."
            .to_owned(),
        Err(closed) => closed.advice(),
    };
    Err(PeerReject::ClosedToken {
        file: file.to_owned(),
        host: Box::new(d),
        why,
    })
}

/// The name of a descriptor file, which is also the id of the sealed token beside it.
fn id_of(file: &str) -> &str {
    file.strip_suffix(".toml").unwrap_or(file)
}

/// What is wrong in a tunnel of a descriptor whose port is `port`, if
/// anything.
fn tunnel_flaw(t: &TunnelSpec, port: u16) -> Option<String> {
    if t.local_port != port {
        return Some(format!(
            "its tunnel local port {} is not its port {}",
            t.local_port, port
        ));
    }
    let bad_socket = t
        .peer_socket
        .as_deref()
        .is_some_and(|s| !s.starts_with('/'));
    let has_target = t.peer_port != 0 || t.peer_socket.is_some();
    if t.destination.trim().is_empty() || !has_target || bad_socket || t.local_port == 0 {
        return Some(format!(
            "its tunnel needs a destination, a local port that is not 0, and a peer port that is \
             not 0 or an absolute peer socket path (destination `{}`, peer port {}, \
             peer socket {:?}, local port {})",
            t.destination, t.peer_port, t.peer_socket, t.local_port
        ));
    }
    None
}

/// Read every `*.toml` in `dir`, sorted by file name, and [`fold`] them. A
/// missing directory is not an error — it is a fleet of one. A directory or an
/// entry that cannot be read is a [`PeerReject::Unreadable`], so the fleet
/// view shows the failure instead of an empty fleet.
pub fn read_store(dir: &Path) -> (Vec<PeerDescriptor>, Vec<PeerReject>) {
    let store = dir.parent().unwrap_or(Path::new(""));
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            KEPT.keep_peers(store, &[]);
            return (Vec::new(), Vec::new());
        }
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "failed to read the peer store");
            let unreadable = PeerReject::Unreadable {
                path: dir.display().to_string(),
                why: e.to_string(),
            };
            return (Vec::new(), vec![unreadable]);
        }
    };
    let mut records: Vec<(String, String)> = Vec::new();
    let mut rejected: Vec<PeerReject> = Vec::new();
    for (n, entry) in entries.enumerate() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                // The fleet row's id is the path: an entry number keeps two
                // failures in one directory from collapsing into one row.
                rejected.push(PeerReject::Unreadable {
                    path: format!("{} (entry {})", dir.display(), n + 1),
                    why: e.to_string(),
                });
                continue;
            }
        };
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let file = entry.file_name().to_string_lossy().into_owned();
        match std::fs::read_to_string(&path) {
            Ok(text) => records.push((file, text)),
            Err(e) => rejected.push(PeerReject::Malformed {
                file,
                why: e.to_string(),
            }),
        }
    }
    records.sort_by(|a, b| a.0.cmp(&b.0));
    let ids: Vec<&str> = records.iter().map(|(file, _)| id_of(file)).collect();
    KEPT.keep_peers(store, &ids);
    let (accepted, mut folded) =
        fold_with(&records, |file, text, d| with_token(store, file, text, d));
    rejected.append(&mut folded);
    (accepted, rejected)
}

/// Each peer of the store `dir` that this daemon knows, also one whose access token does not
/// open: that one has an empty token.
pub fn known_in(dir: &Path) -> Vec<PeerDescriptor> {
    let (mut known, rejected) = read_store(dir);
    known.extend(rejected.into_iter().filter_map(|reject| match reject {
        PeerReject::ClosedToken { host, .. } => Some(*host),
        PeerReject::Malformed { .. }
        | PeerReject::IncompatibleVersion { .. }
        | PeerReject::DuplicateIdentity { .. }
        | PeerReject::Unreadable { .. } => None,
    }));
    known
}

/// Read the peer store off the reactor. A panic inside `read_store` degrades to
/// "no peers announced", so it is LOGGED rather than swallowed — silently
/// shorter is exactly the failure the fleet view must never show.
pub(crate) async fn read_peer_store(dir: PathBuf) -> (Vec<PeerDescriptor>, Vec<PeerReject>) {
    match tokio::task::spawn_blocking(move || read_store(&dir)).await {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!(error = %e, "reading the peer store failed; serving no peers");
            (Vec::new(), Vec::new())
        }
    }
}

/// Write `d` as `<store_dir>/peers/<daemon_id>.toml`, creating the directory and
/// restricting the file to the owner. Returns the written path. With a tunnel, the token goes to
/// its own sealed file.
///
/// The owner-only call is best-effort by construction: on a `/mnt/c` drvfs mount
/// (the WSL→Windows announce path) 9p silently ignores the mode, leaving only the
/// Windows profile ACL (ADR-0052 §3).
pub fn write_descriptor(store_dir: &Path, d: &PeerDescriptor) -> Result<PathBuf> {
    let peers = store_dir.join("peers");
    std::fs::create_dir_all(&peers)
        .with_context(|| format!("creating the peer store {}", peers.display()))?;
    let path = peers.join(format!("{}.toml", d.daemon_id));
    let text = toml::to_string_pretty(d).context("serializing the peer descriptor")?;
    if d.tunnel.is_some() {
        let place = token::place(&d.daemon_id);
        let taken = (place.take)(&text)?.context("the host has no access token")?;
        place.save(&path, Some(&taken.value), Some(&taken.settings))?;
    } else {
        crate::owner_only::write_owner_only(&path, text.as_bytes())?;
    }
    Ok(path)
}

/// Forgets the peer `daemon_id` of `store_dir`: its token, then its descriptor. One that is not
/// there is forgotten already.
pub fn remove_descriptor(store_dir: &Path, daemon_id: &str) -> Result<()> {
    let path = store_dir.join("peers").join(format!("{daemon_id}.toml"));
    token::place(daemon_id).save(&path, None, None)?;
    Ok(())
}
