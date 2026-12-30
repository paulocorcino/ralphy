//! The attention list: the requests this daemon's own sources open
//! (docs/adr/0085 D10, D11, D13). Each daemon works out its own list; the
//! daemon the page talks to joins its peers' lists (`routes/api_attention.rs`).
//!
//! A request shows only what is in the agent state: the vendor, the console,
//! the kind, its age (`since`) and the one-line detail (D13). A run's request
//! comes from its snapshot, which [`tick`] reads from each registered repo; a
//! finished run's requests come from the final snapshot in its run folder,
//! and last until the operator dismisses them ([`dismissals`], D12), a newer
//! run works the same issue, or the run folder is removed.

use ralphy_run_snapshot::{IssueBlock, RunSnapshot};

use crate::agent_state::Unreported;
use crate::session::SessionInfo;

pub(crate) mod cloud;
pub(crate) mod dismissals;
pub(crate) mod done;
mod finals;
pub(crate) mod sealed;
pub(crate) mod telegram;
pub(crate) mod tick;

/// The kind of a request. Matched exhaustively, so a new kind has to say
/// where it comes from and whether it may be dismissed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kind {
    /// A console whose agent state is `waiting`.
    ConsoleWaiting,
    /// A console whose hooks sent nothing: Ralphy cannot see its agent.
    ConsoleSilent,
    /// A console that finished the turn the operator marked "tell me when it
    /// is done" for. It lasts until the operator opens the console or
    /// dismisses it.
    ConsoleDone,
    /// A run whose agent (`phase.agent` of its snapshot) is `waiting`.
    RunWaiting,
    /// An issue a finished run ended `blocked`, `hitl` or `needs_split`, or
    /// whose agent the idle watchdog stopped.
    RunFinished,
    /// An open vault whose password the operator has not given for 14 days
    /// (ADR-0092 D7). It lasts until the operator answers the check.
    VaultPasswordCheck,
    /// A vault whose current values leave no room for a changed file (ADR-0092 D8). It
    /// lasts while the vault is full.
    VaultFull,
    /// An Agent worktree a console made outside the primary (ADR-0100 D6).
    WorktreeOutside,
    /// An Agent worktree the collector kept, with the reason (ADR-0100 D9).
    WorktreeKept,
    /// A vault whose last send to its cloud copy failed (ADR-0103 D10). It lasts until a
    /// good send of the vault.
    CloudSendFailed,
    /// A vault whose last send found the storage provider account full (ADR-0103 D13). It
    /// lasts until a good send of the vault.
    CloudQuotaFull,
    /// A cloud copy with two heads or more: versions sent from one parent (ADR-0103 D11). It
    /// lasts until the operator picks one of them.
    CloudConflict,
    /// A vault change that waited 24 hours on a daemon with no connection of its own, with no
    /// main daemon to send it (ADR-0103, amendment 2026-12-14). It lasts until a send of it.
    CloudNoSender,
    /// A vault with no cloud copy: the vault space is off, the vault is excluded, or no send of
    /// it has succeeded. It lasts until a good send of the vault, or until the operator
    /// dismisses it.
    VaultOnlyHere,
    /// This machine's memory state was "short" for 30 s (ADR-0107 D12). It lasts until the
    /// level is back to normal.
    MemoryShort,
    /// A local fixed volume under 5 % and under 5 GB free (ADR-0107 D12). It lasts until the
    /// volume is above 10 % or above 10 GB free.
    DiskNearlyFull,
    /// A secret of the store, or the store key, that does not open (ADR-0109 D5). It lasts
    /// while the failure lasts.
    SecretClosed,
}

impl Kind {
    /// Whether a dismissed request of this kind is listed again when its
    /// source ends and starts once more, with a new `since` under the same
    /// id (docs/adr/0085 D12, amendment of 2026-12-29).
    pub(crate) fn comes_back(self) -> bool {
        match self {
            Kind::ConsoleWaiting
            | Kind::RunWaiting
            | Kind::VaultPasswordCheck
            | Kind::VaultFull
            | Kind::CloudSendFailed
            | Kind::CloudQuotaFull
            | Kind::CloudConflict
            | Kind::CloudNoSender
            | Kind::MemoryShort
            | Kind::DiskNearlyFull
            | Kind::SecretClosed => true,
            Kind::ConsoleSilent
            | Kind::ConsoleDone
            | Kind::RunFinished
            | Kind::WorktreeOutside
            | Kind::WorktreeKept
            | Kind::VaultOnlyHere => false,
        }
    }
}

/// One request on the wire of `GET /api/attention`. `id` is
/// `console:<session id>` for a waiting console, `silent:<session id>` for a
/// silent one, `done:<session id>:<n>` for the
/// n-th finished turn a console was marked for, `run:<runid>` for a run,
/// `issue:<run stamp>:<issue>` for a finished run's issue, `vault:<vault id>` for a full
/// vault and `vault-check:<vault id>` for a vault's password check, `cloud:<vault id>` for a
/// failed send of a vault, `cloud-conflict:<vault id>` for a cloud copy in conflict,
/// `vault-only-here:<vault id>` for a vault with no cloud copy, `machine-memory` for short
/// memory and `machine-disk:<mount>` for a nearly full disk (`/` in the mount as `%2F`),
/// `secret:<key>` for a secret that does not open; a peer's request reaches the page with `id`,
/// `console` and `repo` prefixed `<daemon_id>/`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AttentionRequest {
    pub id: String,
    pub kind: Kind,
    pub vendor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console: Option<String>,
    /// The console's name, when it has one; a main daemon's message for a
    /// peer's console names it from here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// When the request opened: the agent state's own `since`.
    pub since: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Always true: every request can be dismissed. An older page and an
    /// older peer have requests that cannot, so the field stays on the wire.
    pub dismissable: bool,
}

/// The body of `GET /api/attention`. `present` is only in the `?local=1`
/// reply: whether the operator is at one of the pages of the daemon that
/// answers (docs/adr/0085 D14). A main daemon reads it from each peer, and
/// an older peer, which has no such field, is "not present".
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct AttentionList {
    pub(crate) requests: Vec<AttentionRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) present: Option<bool>,
    /// In a daemon's own list (`?local=1`): whether its machine has a bot,
    /// so its runs can send their own messages. `None` from an older daemon,
    /// whose runs are taken to send their own (ADR-0085 D14, amendment of
    /// 2026-11-03, A4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) own_bot: Option<bool>,
}

/// Who reads a peer's request, which decides its `repo`: the page finds the
/// console under the peer's repo ref, so it reads `repo` prefixed; a person
/// reads the repo as the peer's slug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeerReader {
    Page,
    Person,
}

/// A peer's request as `reader` reads it. `id` and `console` carry the peer's
/// daemon id (`<daemon_id>/<x>`), so two daemons' `console:1` stay two
/// requests and a link names the peer's console. A peer's vault password check is `None`:
/// the vault verbs never cross to a peer, so only its own page can answer it.
pub(crate) fn from_peer(
    daemon_id: &str,
    mut request: AttentionRequest,
    reader: PeerReader,
) -> Option<AttentionRequest> {
    if request.kind == Kind::VaultPasswordCheck {
        return None;
    }
    let prefix = |value: &str| format!("{daemon_id}/{value}");
    request.id = format!("{daemon_id}/{}", request.id);
    request.console = request.console.as_deref().map(prefix);
    if reader == PeerReader::Page {
        request.repo = request.repo.as_deref().map(prefix);
    }
    Some(request)
}

/// The live run snapshots of one registered repo, under its registry key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunSource {
    pub repo: String,
    pub snapshot: RunSnapshot,
}

/// The final snapshot of a finished run of one registered repo, and the name
/// of its run folder.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FinishedRun {
    pub repo: String,
    /// The run folder's name: `<repo>/.ralphy/runs/<stamp>/`.
    pub stamp: String,
    /// When the run ended (RFC 3339): when it wrote its final snapshot.
    pub ended: String,
    pub snapshot: RunSnapshot,
}

/// What the attention tick read of the runs of every registered repo, the
/// done marks it fired, and the vaults whose password check is due.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunsRead {
    pub live: Vec<RunSource>,
    pub finished: Vec<FinishedRun>,
    pub done: Vec<done::DoneFired>,
    pub vaults: Vec<VaultCheck>,
    /// The vaults a capture found full.
    pub vault_full: Vec<crate::vault::FullVault>,
    /// The vaults whose last send failed.
    pub cloud: Vec<cloud::CloudSend>,
    /// The secrets of this daemon's store that do not open.
    pub sealed: Vec<crate::sealed::Closed>,
}

/// An open vault of a registered repo whose password check is due.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VaultCheck {
    pub repo: String,
    /// The vault id of the key store.
    pub id: String,
    /// The agent worktree of the vault, relative to the repo's folder; `None` for the
    /// primary.
    pub checkout: Option<String>,
    /// When the check became due (RFC 3339).
    pub since: String,
}

/// The detail of a request for an issue whose agent the idle watchdog stopped.
pub(crate) const IDLE_REAPED_DETAIL: &str = "the idle watchdog stopped the agent";

/// The requests the consoles open, in the order of `sessions`, then the
/// finished turns of marked consoles, then the ones the live runs open, then
/// the ones the finished runs open, in the order of `runs`, then the due
/// vault password checks, then the full vaults, then the failed sends of
/// vaults, then the secrets that do not open, then the worktree notices
/// (`crate::worktree_notices`), then the machine warnings (`crate::machine::WARNINGS`).
/// `sessions` is the
/// list as `/api/sessions` shows it, already rendered at the time of the
/// read. A request that `is_dismissed` is not listed.
pub(crate) fn list(
    sessions: &[SessionInfo],
    runs: &RunsRead,
    is_dismissed: &dyn Fn(&AttentionRequest) -> bool,
) -> Vec<AttentionRequest> {
    sessions
        .iter()
        .filter_map(console_request)
        .chain(done::requests(sessions, &runs.done))
        .chain(runs.live.iter().filter_map(run_request))
        .chain(finished_requests(runs))
        .chain(runs.vaults.iter().map(vault_check_request))
        .chain(runs.vault_full.iter().map(vault_full_request))
        .chain(runs.cloud.iter().map(cloud::request))
        .chain(runs.sealed.iter().map(sealed::request))
        .chain(crate::worktree_notices::NOTICES.requests())
        .chain(crate::machine::WARNINGS.requests())
        .filter(|request| !is_dismissed(request))
        .collect()
}

/// One request per console whose shown agent state is `waiting`, and one per
/// silent console, with the silence reason as its detail. A console with no
/// state source by design opens no request: it would stay open for the
/// console's whole life.
fn console_request(info: &SessionInfo) -> Option<AttentionRequest> {
    let state = info.agent_state.as_ref()?;
    // Two ids: a dismissed silence must not hide a later `waiting`.
    let (kind, head, detail) = match state.source {
        Some(Unreported::Silent) => (Kind::ConsoleSilent, "silent", state.reason.clone()),
        None if state.state.as_deref() == Some("waiting") => {
            (Kind::ConsoleWaiting, "console", state.detail.clone())
        }
        Some(Unreported::NoSource) | None => return None,
    };
    Some(AttentionRequest {
        id: format!("{head}:{}", info.id),
        kind,
        vendor: info.agent.clone(),
        console: Some(info.id.to_string()),
        name: info.name.clone(),
        repo: Some(info.repo.clone()),
        run: None,
        issue: None,
        since: state.since.clone(),
        detail,
        dismissable: true,
    })
}

/// One request per run whose agent is `waiting`: the vendor of the phase the
/// run is in, and the issue it works on.
fn run_request(source: &RunSource) -> Option<AttentionRequest> {
    let snap = &source.snapshot;
    let agent = snap.phase.agent.as_ref()?;
    if agent.state != "waiting" {
        return None;
    }
    let kind = Kind::RunWaiting;
    let vendor = if snap.phase.state == "planning" {
        &snap.plan_agent
    } else {
        &snap.exec_agent
    };
    Some(AttentionRequest {
        id: format!("run:{}", snap.runid),
        kind,
        vendor: vendor.clone(),
        console: None,
        name: None,
        repo: Some(source.repo.clone()),
        run: Some(snap.runid.clone()),
        issue: snap.phase.active.map(|n| n.to_string()),
        since: agent.since.clone(),
        detail: agent.detail.clone(),
        dismissable: true,
    })
}

/// One request per issue of a finished run that needs the operator, unless a
/// newer run works the same issue.
fn finished_requests(runs: &RunsRead) -> impl Iterator<Item = AttentionRequest> + '_ {
    runs.finished.iter().flat_map(move |run| {
        run.snapshot
            .issues
            .iter()
            .filter(move |issue| !worked_again(runs, run, issue.number))
            .filter_map(move |issue| finished_request(run, issue))
    })
}

/// What a finished issue asks of the operator, if anything: an idle reap
/// first, else the status the run ended it with. `done`, `skipped`,
/// `non_green` and the other statuses ask nothing.
fn finished_detail(issue: &IssueBlock) -> Option<String> {
    if issue.idle_reaped {
        return Some(IDLE_REAPED_DETAIL.to_owned());
    }
    matches!(issue.status.as_str(), "blocked" | "hitl" | "needs_split")
        .then(|| issue.status.clone())
}

fn finished_request(run: &FinishedRun, issue: &IssueBlock) -> Option<AttentionRequest> {
    let detail = finished_detail(issue)?;
    let kind = Kind::RunFinished;
    Some(AttentionRequest {
        id: format!("issue:{}:{}", run.stamp, issue.number),
        kind,
        vendor: run.snapshot.exec_agent.clone(),
        console: None,
        name: None,
        repo: Some(run.repo.clone()),
        run: Some(run.snapshot.runid.clone()),
        issue: Some(issue.number.to_string()),
        since: run.ended.clone(),
        detail: Some(detail),
        dismissable: true,
    })
}

/// The password check of an open vault. Its detail names the agent worktree,
/// when the vault is not the primary's.
fn vault_check_request(check: &VaultCheck) -> AttentionRequest {
    let kind = Kind::VaultPasswordCheck;
    AttentionRequest {
        id: format!("vault-check:{}", check.id),
        kind,
        vendor: String::new(),
        console: None,
        name: None,
        repo: Some(check.repo.clone()),
        run: None,
        issue: None,
        since: check.since.clone(),
        detail: check.checkout.clone(),
        dismissable: true,
    }
}

/// The request of a full vault: the entry that did not fit is its detail, as a path only
/// (ADR-0092 D14).
fn vault_full_request(full: &crate::vault::FullVault) -> AttentionRequest {
    let kind = Kind::VaultFull;
    AttentionRequest {
        id: format!("vault:{}", full.id),
        kind,
        vendor: String::new(),
        console: None,
        name: None,
        repo: full.repo.clone(),
        run: None,
        issue: None,
        since: full.since.clone(),
        detail: Some(full.path.clone()),
        dismissable: true,
    }
}

/// Whether a run of the same repo that started after `run`, live or
/// finished, has `number` in its issues. The order is the snapshots' own
/// `started_at`; a run whose start cannot be read is never "after".
fn worked_again(runs: &RunsRead, run: &FinishedRun, number: u64) -> bool {
    let started = |snap: &RunSnapshot| {
        ralphy_time::parse_rfc3339(&snap.started_at)
            .ok()
            .map(|(at, _)| at)
    };
    let Some(this) = started(&run.snapshot) else {
        return false;
    };
    let live = runs.live.iter().map(|r| (&r.repo, &r.snapshot));
    let finished = runs.finished.iter().map(|f| (&f.repo, &f.snapshot));
    live.chain(finished).any(|(repo, snap)| {
        *repo == run.repo
            && snap.issues.iter().any(|i| i.number == number)
            && started(snap).is_some_and(|at| at > this)
    })
}

#[cfg(test)]
mod tests;
