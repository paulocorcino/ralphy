//! The forge writes a headless session must not run, for an adapter whose
//! vendor has a deny policy of its own and no pre-tool hook (ADR-0072 D6).
//! The Claude adapter's guard hook keeps a wider list; this one is the
//! minimal set that issue #516 decided: `git push` and every `gh pr` verb
//! that writes. The `gh pr` reads and `gh api` stay allowed.

/// Each denied command as its leading words. A vendor rule matches a command
/// that starts with these words, whatever arguments follow.
pub const DENIED_FORGE_WRITES: [&[&str]; 9] = [
    &["git", "push"],
    &["gh", "pr", "create"],
    &["gh", "pr", "edit"],
    &["gh", "pr", "ready"],
    &["gh", "pr", "reopen"],
    &["gh", "pr", "review"],
    &["gh", "pr", "comment"],
    &["gh", "pr", "merge"],
    &["gh", "pr", "close"],
];

/// The commands of [`DENIED_FORGE_WRITES`] that this process denies its agent:
/// all but `git push` in a run whose repo lets the agent push (ADR-0093 D7).
pub fn denied_forge_writes() -> impl Iterator<Item = &'static [&'static str]> {
    denied_writes(ralphy_proc_util::run_agent_may_push())
}

fn denied_writes(may_push: bool) -> impl Iterator<Item = &'static [&'static str]> {
    DENIED_FORGE_WRITES
        .into_iter()
        .filter(move |words| !(may_push && *words == ["git", "push"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_may_push_still_may_not_write_a_pull_request() {
        let denied: Vec<_> = denied_writes(true).collect();
        assert_eq!(denied, DENIED_FORGE_WRITES[1..]);
        assert_eq!(denied_writes(false).count(), DENIED_FORGE_WRITES.len());
    }
}
