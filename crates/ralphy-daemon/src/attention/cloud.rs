//! The requests of the vault space (ADR-0103 D10, D11, D13): a vault whose last send failed,
//! or found the storage provider account full, which lasts until a good send of that vault;
//! and a cloud copy in conflict, which lasts until the operator picks a version.

use std::path::PathBuf;

use super::tick::{place, Roots};
use super::{AttentionRequest, Kind};
use crate::vault::{Problem, SendProblem};

/// What a request of a full quota says.
pub(crate) const QUOTA_FULL_TEXT: &str = "the Google Drive is full";

/// What the request of a change that waits too long says.
pub(crate) const NO_SENDER_TEXT: &str =
    "a change of the vault waits to be sent, and no daemon sends it";

/// A vault whose last send failed, with the repo that holds its checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CloudSend {
    pub repo: Option<String>,
    /// The agent worktree, relative to the repo's folder, or the whole folder when no
    /// registered repo holds it; `None` for the primary.
    pub checkout: Option<String>,
    pub problem: SendProblem,
}

/// Each of `problems` with the registered repo of `roots` that holds its checkout.
pub(crate) fn located(roots: &Roots, problems: Vec<SendProblem>) -> Vec<CloudSend> {
    problems
        .into_iter()
        .map(|problem| {
            let folder = std::fs::canonicalize(&problem.checkout)
                .unwrap_or_else(|_| PathBuf::from(&problem.checkout));
            let (repo, checkout) = match place(roots, &folder) {
                Some((repo, checkout)) => (Some(repo), checkout),
                None => (None, Some(folder.to_string_lossy().replace('\\', "/"))),
            };
            CloudSend {
                repo,
                checkout,
                problem,
            }
        })
        .collect()
}

/// The request of a vault whose last send failed: the checkout, when it is not the
/// primary, and the reason.
pub(crate) fn request(send: &CloudSend) -> AttentionRequest {
    let (kind, reason, id) = match send.problem.problem {
        Problem::Failed => (Kind::CloudSendFailed, send.problem.error.as_str(), "cloud"),
        Problem::QuotaFull => (Kind::CloudQuotaFull, QUOTA_FULL_TEXT, "cloud"),
        Problem::Conflict => (
            Kind::CloudConflict,
            send.problem.error.as_str(),
            "cloud-conflict",
        ),
        Problem::NoSender => (Kind::CloudNoSender, NO_SENDER_TEXT, "cloud-no-sender"),
        Problem::OnlyHere => return only_here_request(send),
    };
    let detail = match &send.checkout {
        Some(checkout) => format!("{checkout}: {reason}"),
        None => reason.to_owned(),
    };
    AttentionRequest {
        id: format!("{id}:{}", send.problem.vault_id),
        kind,
        vendor: String::new(),
        console: None,
        name: None,
        repo: send.repo.clone(),
        run: None,
        issue: None,
        since: send.problem.since.clone(),
        detail: Some(detail),
        dismissable: kind.dismissable(),
    }
}

/// The request of a vault with no cloud copy: the checkout is its detail, which the page
/// opens the vault modal on; `None` for the primary.
fn only_here_request(send: &CloudSend) -> AttentionRequest {
    let kind = Kind::VaultOnlyHere;
    AttentionRequest {
        id: format!("vault-only-here:{}", send.problem.vault_id),
        kind,
        vendor: String::new(),
        console: None,
        name: None,
        repo: send.repo.clone(),
        run: None,
        issue: None,
        since: send.problem.since.clone(),
        detail: send.checkout.clone(),
        dismissable: kind.dismissable(),
    }
}
