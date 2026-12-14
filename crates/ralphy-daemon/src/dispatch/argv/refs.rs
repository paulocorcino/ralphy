//! The argv composers of the verbs that name a git ref or a worktree: the ref shape gate,
//! and the branch and worktree verbs.

use super::{ArgvError, Verb};

/// The lexical shape of a git ref the workbench may name — a branch to switch
/// to or create, a base to cut from (security audit 2026-09-21, F10/F11). PURE
/// like [`validated_path`](super::paths::validated_path): no git spawn (ADR-0036 — the
/// daemon never runs git), so this is git's `check-ref-format` rules restated, and the CLI's
/// own `check-ref-format`/`rev-parse` gate is what stands in the repo. What
/// this refuses NEVER reaches the CLI: a leading `-` (the `--` guard on the
/// ralphy command line does not survive the hop into `git checkout <name>`),
/// `..`, `@{`, ASCII control and space, `~ ^ : ? * [ \`, a trailing `/` or
/// `.lock`, a `.`-leading component. `origin/main`, `feat/x` and a SHA pass.
fn well_shaped_ref(raw: &str) -> bool {
    !raw.is_empty()
        && !raw.starts_with('-')
        && !raw.ends_with('/')
        && raw.strip_suffix(".lock").is_none()
        && !raw.contains("..")
        && !raw.contains("@{")
        && !raw.contains("//")
        && raw != "@"
        && !raw
            .chars()
            .any(|c| c.is_ascii_control() || c == ' ' || "~^:?*[\\".contains(c))
        && !raw
            .split('/')
            .any(|seg| seg.starts_with('.') || seg.ends_with('.'))
}

/// Compose the argv for a branch Mutate verb: `branch switch -- <name>` /
/// `branch create -- <name>` (issue #199). `<name>` is the sole client input,
/// read from `payload.name`; an empty or ill-shaped name (`well_shaped_ref`)
/// yields [`ArgvError`] and NO argv. The `--` guard ends option parsing on the
/// ralphy command line; the shape gate is what keeps the name from being an
/// option to the `git checkout` behind it.
pub fn branch_argv(verb: Verb, payload: &serde_json::Value) -> Result<Vec<String>, ArgvError> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "a verb this builder does not serve is refused, which fails closed"
    )]
    let sub = match verb {
        Verb::BranchSwitch => "switch",
        Verb::BranchCreate => "create",
        _ => return Err(ArgvError::BadParam("verb")),
    };
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|n| well_shaped_ref(n))
        .ok_or(ArgvError::BadParam("name"))?;
    Ok(vec![
        "branch".to_owned(),
        sub.to_owned(),
        "--".to_owned(),
        name.to_owned(),
    ])
}

/// Compose the argv for the worktree-add Mutate verb: `worktree add
/// [--base=<ref>] -- <name>` (ADR-0063 §2). `name` is read exactly as
/// [`branch_argv`] reads it; `base` is omitted when absent or `null`, becomes
/// the single-token `--base=<ref>` when a non-empty string (dash-safe, like
/// [`label_argv`](super::label_argv)'s `--add=`), and an empty or non-string `base` is a
/// malformed request — [`ArgvError`] and NO argv.
pub fn worktree_add_argv(payload: &serde_json::Value) -> Result<Vec<String>, ArgvError> {
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|n| well_shaped_ref(n))
        .ok_or(ArgvError::BadParam("name"))?;
    // Both shape-gated ([`well_shaped_ref`]): `base` rides as `--base=<ref>` and
    // then becomes the last positional of `git worktree add` (audit F11).
    let base = match payload.get("base") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(
            v.as_str()
                .map(str::trim)
                .filter(|b| well_shaped_ref(b))
                .ok_or(ArgvError::BadParam("base"))?,
        ),
    };
    let mut argv = vec!["worktree".to_owned(), "add".to_owned()];
    if let Some(base) = base {
        argv.push(format!("--base={base}"));
    }
    argv.push("--".to_owned());
    argv.push(name.to_owned());
    Ok(argv)
}

/// Compose the argv for the worktree-remove Mutate verb: `worktree remove --
/// <name>` (ADR-0063 §1's gates run in the CLI; the live-console gate runs in
/// the daemon before this is ever called). `name` is read exactly as
/// [`branch_argv`] reads it — empty/whitespace-only yields [`ArgvError`] and NO
/// argv.
pub fn worktree_remove_argv(payload: &serde_json::Value) -> Result<Vec<String>, ArgvError> {
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .ok_or(ArgvError::BadParam("name"))?;
    Ok(vec![
        "worktree".to_owned(),
        "remove".to_owned(),
        "--".to_owned(),
        name.to_owned(),
    ])
}
