//! One row of `/api/fleet`'s `peers`: a peer as the workbench sees it.

use crate::peer;

/// One peer as the workbench sees it: who it is, where it runs, and what this
/// daemon just observed about it. `state` is the grouping key; `diagnosis` is
/// the sentence shown when that state is not `reachable`.
#[derive(serde::Serialize)]
pub(crate) struct PeerView {
    pub(crate) daemon_id: String,
    pub(crate) name: String,
    pub(crate) avatar: String,
    pub(crate) environment: String,
    /// The peer's OS family, for the icon; empty when its descriptor predates it.
    pub(crate) os: String,
    pub(crate) state: String,
    pub(crate) diagnosis: String,
    /// Whether this peer advertised how to wake it (a WSL unit).
    pub(crate) nudgeable: bool,
    /// Whether this daemon reaches the peer through an `ssh` tunnel it holds.
    pub(crate) tunnel: bool,
    /// The SSH destination and key file of that tunnel, so the Hosts dialog
    /// can fill its form to edit the host (ADR-0067, amendment "the Hosts
    /// dialog", H3). What the descriptor holds; never a secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) destination: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) identity_file: Option<String>,
    /// `<name>.local` when the tunnel reaches the host there and not at the
    /// saved destination.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) address_in_use: Option<String>,
    /// The Ralphy version that the peer last gave; absent before its first answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) version: Option<String>,
    /// `older`, `same`, `newer` or `unknown`, against the version this computer would
    /// send; absent when it has nothing to send.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) update: Option<&'static str>,
    /// A console of this peer can be Always on. False before its first answer.
    pub(crate) keeps_always_on: bool,
}

/// The row of one peer, from its descriptor and the state just observed.
pub(super) fn peer_view(d: &peer::PeerDescriptor, status: &peer::client::PeerStatus) -> PeerView {
    PeerView {
        daemon_id: d.daemon_id.clone(),
        name: d.name.clone(),
        avatar: d.avatar.clone(),
        environment: d.environment.clone(),
        os: d.os.clone(),
        state: status.state().to_owned(),
        diagnosis: status.diagnosis(&d.environment),
        nudgeable: d.nudge.is_some(),
        tunnel: d.tunnel.is_some(),
        destination: d.tunnel.as_ref().map(|t| t.destination.clone()),
        identity_file: d.tunnel.as_ref().and_then(|t| t.identity_file.clone()),
        address_in_use: d
            .tunnel_spec()
            .and_then(|spec| peer::tunnel::tunnels().address_in_use(&d.daemon_id, &spec)),
        version: None,
        update: None,
        keeps_always_on: false,
    }
}

/// The row of a peer record this daemon could not read. A record on an
/// older peer protocol keeps its identity, so its group shows its name. A host whose access
/// token does not open is a whole row, so the Hosts dialog can edit or remove it.
pub(super) fn reject_view(reject: &peer::PeerReject) -> PeerView {
    if let peer::PeerReject::IncompatibleVersion {
        daemon_id,
        environment,
        ..
    } = reject
    {
        return PeerView {
            daemon_id: daemon_id.clone(),
            environment: environment.clone(),
            state: "version-mismatch".to_owned(),
            ..unreadable_view(reject)
        };
    }
    if let peer::PeerReject::ClosedToken { host, why, .. } = reject {
        let status = peer::client::PeerStatus::Refused { why: why.clone() };
        return PeerView {
            diagnosis: why.clone(),
            ..peer_view(host, &status)
        };
    }
    unreadable_view(reject)
}

/// The row of a peer record with no identity this daemon can trust.
fn unreadable_view(reject: &peer::PeerReject) -> PeerView {
    PeerView {
        // A synthetic id keyed on the FILE: the browser groups by
        // `daemon_id`, so a shared empty string would collapse two bad
        // descriptors into one row and lose the first one's diagnosis.
        daemon_id: format!("malformed:{}", reject.file()),
        name: reject.file().to_owned(),
        avatar: "❔".to_owned(),
        environment: "unknown".to_owned(),
        os: String::new(),
        state: "malformed".to_owned(),
        diagnosis: reject.why(),
        nudgeable: false,
        tunnel: false,
        destination: None,
        identity_file: None,
        address_in_use: None,
        version: None,
        update: None,
        keeps_always_on: false,
    }
}
