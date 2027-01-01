//! The worktree findings on the attention list (ADR-0100 D6, D9): a tree a
//! console made outside the primary, and a tree the collector kept for work
//! that would be lost. They come from the JSON of `ralphy worktree origin
//! end` and `ralphy worktree gc`, live in memory, and end with the daemon.

use std::sync::{LazyLock, Mutex, PoisonError};

use serde::de::DeserializeOwned;

use crate::attention::{AttentionRequest, Kind};

/// The notices of this daemon, read by the attention list.
pub(crate) static NOTICES: LazyLock<Notices> = LazyLock::new(Notices::default);

/// The keep reasons that wait for the operator. Every other reason is a tree
/// still in use, a Checkout, or a tree of the operator: nothing to tell.
const REASONS_SHOWN: &[&str] = &["pending-changes", "unique-commits"];

/// What a shown keep reason says to the operator.
fn plain_reason(reason: &str) -> &'static str {
    match reason {
        "pending-changes" => "it has uncommitted changes",
        _ => "its branch has commits that are not merged",
    }
}

#[derive(serde::Deserialize)]
struct NewTree {
    path: String,
    outside_root: bool,
    vendor: String,
}

/// The reply of `origin end --format json`.
#[derive(serde::Deserialize)]
struct OriginEnd {
    trees: Vec<NewTree>,
}

#[derive(serde::Deserialize)]
struct KeptTree {
    path: String,
    reason: String,
}

/// The part of the reply of `gc --format json` a notice reads.
#[derive(serde::Deserialize)]
struct GcReport {
    #[serde(default)]
    removed: Vec<String>,
    kept: Vec<KeptTree>,
}

struct Notice {
    id: String,
    kind: Kind,
    repo: String,
    path: String,
    vendor: String,
    since: String,
    detail: String,
}

impl Notice {
    /// Say that the tree outside is gone when `removed`, of `repo`, names it.
    fn say_removed(&mut self, repo: &str, removed: &[String]) {
        let gone = self.repo == repo && removed.contains(&self.path);
        if gone && self.kind == Kind::WorktreeOutside {
            self.detail = format!("{} (already removed: it held no work)", self.path);
        }
    }
}

/// What one notice says of one tree of `repo`.
struct Finding<'a> {
    kind: Kind,
    repo: &'a str,
    path: &'a str,
    vendor: &'a str,
    detail: &'a str,
}

#[derive(Default)]
struct Inner {
    list: Vec<Notice>,
    made: u64,
}

impl Inner {
    /// Add a notice unless one of `kind` for `repo` and `path` with this
    /// detail is already listed.
    fn add(&mut self, found: &Finding<'_>) {
        let Finding {
            kind,
            repo,
            path,
            vendor,
            detail,
        } = *found;
        let listed = self
            .list
            .iter()
            .any(|n| n.kind == kind && n.repo == repo && n.path == path && n.detail == detail);
        if listed {
            return;
        }
        self.made += 1;
        let now = jiff::Timestamp::now();
        self.list.push(Notice {
            // A `/` would read as a peer's id; the time keeps an id unique
            // across restarts, since dismissals are stored.
            id: format!("worktree:{}.{}", now.as_millisecond(), self.made),
            kind,
            repo: repo.to_owned(),
            path: path.to_owned(),
            vendor: vendor.to_owned(),
            since: ralphy_time::secs_z(now),
            detail: detail.to_owned(),
        });
    }
}

/// The worktree notices, per repo.
#[derive(Default)]
pub(crate) struct Notices {
    inner: Mutex<Inner>,
}

impl Notices {
    /// Note each tree outside the primary in the `origin end` reply `stdout`
    /// of the console of `repo`.
    pub(crate) fn origin_ended(&self, repo: &str, stdout: &[u8]) {
        let Some(reply) = json_line::<OriginEnd>(stdout) else {
            tracing::warn!(repo, "the reply of worktree origin end is not its JSON");
            return;
        };
        let mut inner = self.lock();
        for tree in reply.trees.iter().filter(|t| t.outside_root) {
            inner.add(&Finding {
                kind: Kind::WorktreeOutside,
                repo,
                path: &tree.path,
                vendor: &tree.vendor,
                detail: &tree.path,
            });
        }
    }

    /// Replace the kept trees of `repo` with the ones of the `gc` reply
    /// `stdout`. A notice that stays keeps its id, so a dismissal holds. The
    /// notice of a tree outside that the collector removed says so.
    pub(crate) fn collected(&self, repo: &str, stdout: &[u8]) {
        let Some(report) = json_line::<GcReport>(stdout) else {
            tracing::warn!(repo, "the reply of worktree gc is not its JSON");
            return;
        };
        let shown: Vec<&KeptTree> = report
            .kept
            .iter()
            .filter(|k| REASONS_SHOWN.contains(&k.reason.as_str()))
            .collect();
        let mut inner = self.lock();
        for notice in &mut inner.list {
            notice.say_removed(repo, &report.removed);
        }
        inner.list.retain(|n| {
            n.kind != Kind::WorktreeKept
                || n.repo != repo
                || shown
                    .iter()
                    .any(|k| k.path == n.path && plain_reason(&k.reason) == n.detail)
        });
        for kept in shown {
            inner.add(&Finding {
                kind: Kind::WorktreeKept,
                repo,
                path: &kept.path,
                vendor: "",
                detail: plain_reason(&kept.reason),
            });
        }
    }

    /// The notices as requests of the attention list, oldest first.
    pub(crate) fn requests(&self) -> Vec<AttentionRequest> {
        self.lock()
            .list
            .iter()
            .map(|n| AttentionRequest {
                id: n.id.clone(),
                kind: n.kind,
                vendor: n.vendor.clone(),
                console: None,
                name: None,
                repo: Some(n.repo.clone()),
                run: None,
                issue: None,
                since: n.since.clone(),
                detail: Some(n.detail.clone()),
                dismissable: true,
            })
            .collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The first line of `stdout` that is the JSON of `T`.
fn json_line<T: DeserializeOwned>(stdout: &[u8]) -> Option<T> {
    String::from_utf8_lossy(stdout)
        .lines()
        .find_map(|line| serde_json::from_str(line.trim()).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: &str = concat!(
        r#"{"removed":[],"pruned":[],"kept":[{"path":"C:/r/.claude/worktrees/a","#,
        r#""reason":"pending-changes"}],"refused":[],"branches_kept":[]}"#
    );

    #[test]
    fn the_notice_of_a_tree_outside_says_when_the_collector_removed_it() {
        let notices = Notices::default();
        let ended = concat!(
            r#"{"trees":[{"path":"C:/gone","outside_root":true,"vendor":"cursor"},"#,
            r#"{"path":"C:/stays","outside_root":true,"vendor":"cursor"}]}"#
        );
        notices.origin_ended("o/r", ended.as_bytes());
        notices.origin_ended("o/other", ended.as_bytes());
        notices.collected("o/r", br#"{"removed":["C:/gone"],"kept":[]}"#);
        let requests = notices.requests();
        let details: Vec<&str> = requests
            .iter()
            .filter_map(|r| r.detail.as_deref())
            .collect();
        assert_eq!(
            details,
            [
                "C:/gone (already removed: it held no work)",
                "C:/stays",
                "C:/gone",
                "C:/stays"
            ]
        );
    }

    /// ADR-0100 D9: a tree the collector keeps is listed with the reason.
    #[test]
    fn a_kept_tree_is_an_attention_notice_with_its_reason() {
        let notices = Notices::default();
        notices.collected("o/r", KEPT.as_bytes());
        let requests = notices.requests();
        assert_eq!(requests.len(), 1, "one kept tree is one notice");
        let request = &requests[0];
        assert_eq!(request.kind, Kind::WorktreeKept);
        assert_eq!(
            request.detail.as_deref(),
            Some("it has uncommitted changes")
        );
        assert_eq!(request.repo.as_deref(), Some("o/r"));
        assert!(request.dismissable);

        notices.collected("o/r", KEPT.as_bytes());
        assert_eq!(
            notices.requests(),
            requests,
            "the same tree keeps its notice"
        );
        notices.collected("o/r", br#"{"kept":[]}"#);
        assert!(
            notices.requests().is_empty(),
            "a tree no longer kept leaves"
        );
    }
}
