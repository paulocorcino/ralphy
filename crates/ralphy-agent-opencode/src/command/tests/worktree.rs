use super::*;

/// opencode's documented wildcard rule: `*` is any run of characters, `?` is
/// one character, and the pattern must match the whole command.
pub(super) fn glob(pattern: &str, text: &str) -> bool {
    let mut pattern_chars = pattern.chars();
    let mut text_chars = text.chars();
    match (pattern_chars.next(), text_chars.next()) {
        (None, first) => first.is_none(),
        (Some('*'), first) => {
            glob(pattern_chars.as_str(), text)
                || first.is_some_and(|_| glob(pattern, text_chars.as_str()))
        }
        (Some(p), Some(c)) if p == '?' || p == c => {
            glob(pattern_chars.as_str(), text_chars.as_str())
        }
        _ => false,
    }
}

/// Every session denies `remove`, and an `add` or a `move` to a path that
/// starts outside the project; the same commands at a plain relative path,
/// `prune` and the read commands stay allowed.
#[test]
fn every_session_denies_the_worktree_commands() {
    let skills = std::env::temp_dir();
    for skills_dir in [None, Some(skills.as_path())] {
        let cfg = injected_config(&v1_command(None, None, Path::new("/repo"), skills_dir));
        let rules = cfg["permission"]["bash"]
            .as_object()
            .expect("permission.bash is a map");
        let denied = |command: &str| rules.keys().any(|p| glob(p, command));
        for command in [
            "git worktree remove ../w",
            "git worktree move a ../b",
            "git worktree move -f a D:/b",
            "git worktree add ../w",
            "git worktree add /tmp/w",
            "git worktree add ~/w",
            r"git worktree add C:\w",
            "git worktree add D:/w",
        ] {
            assert!(denied(command), "{command} must be denied");
        }
        for command in [
            "git worktree list",
            "git worktree add .claude/worktrees/w",
            "git worktree add work",
            "git worktree move a .claude/worktrees/b",
            "git worktree prune",
            "git status",
        ] {
            assert!(!denied(command), "{command} must stay allowed");
        }
    }
}
