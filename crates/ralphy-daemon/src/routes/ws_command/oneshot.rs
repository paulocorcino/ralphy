//! The non-streaming verbs: spawn-and-collect and the Observe family,
//! answered by effect class (ADR-0036 §2, ADR-0063 §2).

use std::path::{Path, PathBuf};

use anyhow::Result;

use encoding_rs::Encoding;

use crate::routes::blocking_read;
use crate::{checkout, confine, dispatch, note, protocol, session, textcodec};

mod collect;
mod failure;
mod observe;
mod write;

/// The optional `encoding` of a `file.read`/`file.write` payload (ADR-0036
/// amendment 2026-09-22): a WHATWG label, or absent. A label the decoder
/// cannot name is the ready-made refusal `unknown encoding` — never a silent
/// fall-through to detection, which would answer with bytes the client did not
/// ask for.
fn encoding_param(cmd: &protocol::Command) -> Result<Option<&'static Encoding>, serde_json::Value> {
    match cmd.payload.get("encoding").and_then(|v| v.as_str()) {
        None => Ok(None),
        Some(name) => textcodec::label(name)
            .map(Some)
            .ok_or_else(|| serde_json::json!({ "status": "error", "reason": "unknown encoding" })),
    }
}

/// The reply when a Query or Mutate command passed the reply deadline. The
/// command is not stopped.
pub(crate) const STILL_RUNNING: &str =
    "The command is still running after 60 seconds. Ralphy did not stop it, \
    and its answer will not come here.";

/// The reply when no command slot was free within the reply deadline.
pub(crate) const NO_SLOT: &str =
    "Ralphy is busy: 8 commands are still running, and this one did not start. Try again later.";

/// The reply for a Query or Mutate that gave no answer in time.
pub(crate) fn not_answered(collected: &dispatch::Collected) -> Option<serde_json::Value> {
    let message = match collected {
        dispatch::Collected::StillRunning => STILL_RUNNING,
        dispatch::Collected::NoSlot => NO_SLOT,
        dispatch::Collected::Done(..) | dispatch::Collected::Failed(_) => return None,
    };
    Some(serde_json::json!({ "status": "error", "message": message }))
}

/// The error reply of a collected command that exited non-zero: its own text,
/// stdout then stderr.
pub(crate) fn failed_reply(output: &dispatch::CollectedOutput) -> serde_json::Value {
    serde_json::json!({
        "status": "error",
        "message": String::from_utf8_lossy(&output.merged()).trim(),
    })
}

/// Spawn-and-COLLECT a config CLI invocation (`config get|set|unset`) for a
/// Query/Mutate verb off the tokio runtime (ADR-0036 §2): unlike the streaming
/// Spawn path, a config verb yields ONE collected reply. It waits for one of the
/// shared command slots and answers within [`dispatch::REPLY_DEADLINE`]. Runs in
/// `cwd` with the dispatch `daemon_id`.
pub(crate) async fn collect_config(
    argv: Vec<String>,
    cwd: PathBuf,
    daemon_id: Option<String>,
) -> dispatch::Collected {
    dispatch::collect_within(
        std::sync::Arc::new(dispatch::TwoPipeSpawner),
        dispatch::ralphy_exe(),
        argv,
        cwd,
        daemon_id,
        dispatch::COLLECT_SLOTS.clone(),
        dispatch::REPLY_DEADLINE,
    )
    .await
}

/// Resolve the optional `checkout` key of `cmd` against `repo_path`, and
/// confine its folder there. `Err` is the reply to send in its place: `unknown
/// checkout` for a name that does not resolve or a folder that leaves the root
/// (the text the shell drops its selection on), `unavailable` when the read
/// could not run. The reads are filesystem reads like every Observe sibling:
/// off the runtime, so a cold `/mnt/c` never parks a worker.
pub(crate) async fn checkout_of(
    cmd: &protocol::Command,
    repo_path: &Path,
) -> Result<Option<checkout::ConfinedCheckout>, serde_json::Value> {
    let (payload, root) = (cmd.payload.clone(), repo_path.to_path_buf());
    let confined = blocking_read(move || match checkout::from_payload(&payload, &root)? {
        None => Ok(None),
        Some(c) => c.confine(&root).map(Some).map_err(|e| {
            confine::miss(
                checkout::CheckoutError::Unknown,
                "confining the checkout",
                &e,
            )
        }),
    })
    .await;
    match confined {
        Some(Ok(c)) => Ok(c),
        Some(Err(e)) => Err(serde_json::json!({ "status": "error", "message": e.to_string() })),
        None => Err(serde_json::json!({ "status": "error", "reason": "unavailable" })),
    }
}

/// The `current_dir` of a spawn-and-collect verb: the selected worktree for the
/// git-backed family (`Verb::takes_checkout_cwd`), the registry path for every
/// other verb — which never reads the key, so it never answers `unknown
/// checkout` either. Resolved AFTER the argv composed (a malformed param keeps
/// its "invalid … options" reply) and BEFORE any spawn. The cwd is the lexical
/// folder of the confined checkout: a `.ralphy/worktrees/<name>` that is a
/// symlink out of the repo is `unknown checkout`, never a cwd for `changes
/// discard`.
pub(crate) async fn spawn_cwd(
    verb: dispatch::Verb,
    cmd: &protocol::Command,
    repo_path: &Path,
) -> Result<PathBuf, serde_json::Value> {
    if !verb.takes_checkout_cwd() {
        return Ok(repo_path.to_path_buf());
    }
    Ok(checkout_of(cmd, repo_path)
        .await?
        .map_or_else(|| repo_path.to_path_buf(), |c| c.cwd().to_path_buf()))
}

/// Answer one non-streaming verb by effect class. The optional `checkout`
/// argument (ADR-0036 `checkout` amendment, ADR-0063 §2) is read by each class
/// that honours it, and becomes a rel PREFIX under the same registered root
/// (`checkout::from_payload`), so confinement never learns a second root. The
/// git-backed verbs (`Verb::takes_checkout_cwd`) run their composed command
/// with the worktree as `current_dir` (ADR-0063 §2) — the argv is unchanged; a
/// worktree act is neither held by nor holds the primary's run lock (the
/// worktree has no `.ralphy/`; the lock is the primary tree's).
/// `worktree.remove` is gated before its argv is composed (ADR-0063 §2): while
/// a live session of `slug` was spawned in that worktree, the reply is `has a
/// live console` and nothing is spawned — the session table is the daemon's
/// alone, so the CLI cannot apply this gate.
pub(crate) async fn execute_oneshot(
    verb: dispatch::Verb,
    cmd: &protocol::Command,
    repo: OneshotRepo<'_>,
    daemon_id: Option<&str>,
    sessions: &session::SessionManager,
) -> Option<serde_json::Value> {
    let repo_path = repo.path;
    match verb.effect_class() {
        dispatch::EffectClass::Observe => Some(observe::observe(verb, cmd, repo_path).await),
        dispatch::EffectClass::Write => Some(write::write(verb, cmd, repo_path).await),
        dispatch::EffectClass::Query => Some(collect::query(verb, cmd, repo_path, daemon_id).await),
        dispatch::EffectClass::Mutate => {
            Some(collect::mutate(verb, cmd, repo, daemon_id, sessions).await)
        }
        dispatch::EffectClass::Spawn | dispatch::EffectClass::Native => None,
    }
}

/// The repo a one-shot verb runs in, with its registry-derived aliases.
#[derive(Clone, Copy)]
pub(crate) struct OneshotRepo<'a> {
    pub(crate) slug: &'a str,
    pub(crate) path: &'a Path,
    pub(crate) aliases: &'a std::collections::BTreeMap<String, String>,
}

/// Answer `note.write` (ADR-0064 §5): the markdown the card holds is packed
/// into a `.note` container and written to the client's `path`, under the
/// selected checkout's root when one was named.
///
/// The client names a path here — unlike the clipboard drop, whose name the
/// daemon chooses — because a note is the operator's own document and §4 lets
/// them keep it wherever they back it up. What the VERB fixes instead is the
/// target CLASS: only a `.note`, and only bytes this daemon encoded. Every
/// other guard is the generic one — [`note::write`] goes through the same
/// confinement and denylist as [`fswrite`], whose single carve-out is the
/// notes landing directory.
///
/// An absent `markdown` is a refusal, never an empty save: a malformed payload
/// must not be the way a note is emptied.
async fn note_write(cmd: &protocol::Command, repo_path: &Path) -> serde_json::Value {
    let checkout = match checkout_of(cmd, repo_path).await {
        Ok(c) => c,
        Err(reply) => return reply,
    };
    let Some(markdown) = cmd.payload.get("markdown").and_then(|v| v.as_str()) else {
        return serde_json::json!({
            "status": "error",
            "reason": "refused",
            "message": "A note write needs its Markdown.",
        });
    };
    let rel = cmd
        .payload
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    // `checkout_of` confined the worktree folder against the REGISTERED root:
    // a `.ralphy/worktrees/<name>` that is a symlink out of the repo is
    // `unknown checkout`, never a root a write confines against.
    let root = checkout.map_or_else(|| repo_path.to_path_buf(), |c| c.root().to_path_buf());
    let markdown = markdown.to_owned();
    match blocking_read(move || note::write(&root, &rel, &markdown)).await {
        Some(Ok(())) => serde_json::json!({ "status": "ok" }),
        Some(Err(e)) => serde_json::json!({ "status": "error", "reason": e.reason() }),
        None => serde_json::json!({ "status": "error", "reason": "unavailable" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_late_replies_name_the_real_limits() {
        let seconds = format!("after {} seconds", dispatch::REPLY_DEADLINE.as_secs());
        assert!(STILL_RUNNING.contains(&seconds), "{STILL_RUNNING}");
        let slots = format!(
            "{} commands are still running",
            dispatch::MAX_COLLECT_CHILDREN
        );
        assert!(NO_SLOT.contains(&slots), "{NO_SLOT}");
    }
}
