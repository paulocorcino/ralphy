//! The registry verbs on the `spawn` channel, `POST /api/command` and
//! `/api/peer/command` (ADR-0036 amendment "the registry verbs"): `dir.list`
//! and `project.add`. They name a daemon, not a repo. The daemon that owns
//! the disk serves them; the browser's daemon relays them to a peer, and the
//! peer never routes them again.

use std::path::{Path, PathBuf};

use super::{collect_config, not_answered};
use crate::dispatch::{self, Verb};
use crate::protocol::Command;
use crate::vault::VaultCaller;
use crate::{dir_list, registry};

/// Serve a registry verb against THIS daemon's disk and registry. One reply
/// frame either way. Only the operator gets the files of a `dir.list`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the caller sends only registry verbs here and `Verb` has over 60 variants"
)]
pub(crate) async fn serve_registry(
    cmd: &Command,
    verb: Verb,
    registry_path: &Path,
    daemon_id: Option<&str>,
    caller: VaultCaller,
) -> serde_json::Value {
    match verb {
        Verb::DirList => dir_list_reply(&cmd.payload, registry_path, caller).await,
        Verb::ProjectAdd => project_add_reply(&cmd.payload, registry_path, daemon_id).await,
        _ => serde_json::json!({ "status": "error", "message": "unknown verb" }),
    }
}

async fn dir_list_reply(
    payload: &serde_json::Value,
    registry_path: &Path,
    caller: VaultCaller,
) -> serde_json::Value {
    let path = match payload.get("path") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(_) => {
            return serde_json::json!({ "status": "error", "message": "invalid folder path" });
        }
    };
    // One-way door: `files` is an optional bool; the reply gains `files` only when it is true
    // and the caller is the operator, or a relay with a grant of the project it names
    // (ADR-0092 D10c). A bearer (the CLI) gets folders only, as before.
    let asked = payload.get("files").and_then(serde_json::Value::as_bool) == Some(true);
    let with_files = asked
        && match caller {
            VaultCaller::Operator => true,
            VaultCaller::Relay { granted } => granted,
            VaultCaller::Bearer => false,
        };
    let registry_path = registry_path.to_path_buf();
    let listed = tokio::task::spawn_blocking(move || {
        let store = registry::load_from(&registry_path)?;
        let home = ralphy_proc_util::home_dir();
        anyhow::Ok(dir_list::list(path.as_deref(), &store, home.as_deref()))
    })
    .await;
    match listed {
        Ok(Ok(Ok(listing))) => {
            let mut reply = serde_json::to_value(&listing).expect("a listing always serializes");
            let fields = reply
                .as_object_mut()
                .expect("a listing serializes as an object");
            fields.insert("status".into(), serde_json::json!("ok"));
            if with_files {
                fields.insert("files".into(), serde_json::json!(listing.files));
                fields.insert("more_files".into(), serde_json::json!(listing.more_files));
            }
            reply
        }
        Ok(Ok(Err(refusal))) => {
            serde_json::json!({ "status": "error", "message": refusal.message() })
        }
        Ok(Err(e)) => {
            tracing::warn!(
                error = %format!("{e:#}"),
                "failed to load the repo registry for dir.list"
            );
            serde_json::json!({ "status": "error", "message": "repo registry unreadable" })
        }
        Err(e) => {
            tracing::warn!(error = %e, "the dir.list task did not finish");
            serde_json::json!({ "status": "error", "message": "folder listing failed" })
        }
    }
}

async fn project_add_reply(
    payload: &serde_json::Value,
    registry_path: &Path,
    daemon_id: Option<&str>,
) -> serde_json::Value {
    // The argv checks run before anything spawns: a refusal is one error frame.
    let argv = match dispatch::project_add_argv(payload) {
        Ok(argv) => argv,
        Err(e) => {
            tracing::warn!(error = %e, "refused a project.add with invalid params");
            let message = match e {
                dispatch::ArgvError::BadParam("gitName" | "gitEmail") => {
                    "invalid git name or email"
                }
                dispatch::ArgvError::BadParam(_) => "invalid folder path",
            };
            return serde_json::json!({ "status": "error", "message": message });
        }
    };
    let path = PathBuf::from(argv.last().expect("the argv ends with the path"));
    // `daemon add` takes the path as given; the store directory is a cwd that
    // always exists and names no project.
    let cwd = registry_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    match collect_config(argv, cwd, daemon_id.map(str::to_owned)).await {
        dispatch::Collected::Done(Some(0), _) => added_reply(registry_path, path).await,
        dispatch::Collected::Done(_, output) => failed_reply(&cli_message(&output.merged())),
        dispatch::Collected::Failed(e) => {
            tracing::warn!(error = %format!("{e:#}"), "project.add failed to run");
            serde_json::json!({ "status": "error", "message": "project add failed to run" })
        }
        late @ (dispatch::Collected::StillRunning | dispatch::Collected::NoSlot) => {
            not_answered(&late).expect("a late answer has a reply")
        }
    }
}

/// The reply to a failed `daemon add`. A missing git identity becomes a
/// question the dialog can answer, so it carries `needs` and plain text.
fn failed_reply(message: &str) -> serde_json::Value {
    let needs_identity = message.contains(dispatch::GIT_IDENTITY_MISSING);
    let text = if needs_identity {
        "git has no name and email for commits on this computer"
    } else {
        message
    };
    let mut reply = serde_json::json!({ "status": "error", "message": text });
    if needs_identity {
        if let Some(fields) = reply.as_object_mut() {
            fields.insert("needs".to_owned(), serde_json::json!("gitIdentity"));
        }
    }
    reply
}

/// The failing CLI's own text, without the `Error: ` that `main` prints first.
fn cli_message(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    text.strip_prefix("Error: ").unwrap_or(text).to_owned()
}

/// `daemon add` wrote the registry; read it back for the slug and the path it
/// registered. The entry is the one whose root holds the requested folder
/// (a subfolder registers its repo root); the deepest root wins.
async fn added_reply(registry_path: &Path, requested: PathBuf) -> serde_json::Value {
    let registry_path = registry_path.to_path_buf();
    let found = tokio::task::spawn_blocking(move || {
        let store = registry::load_from(&registry_path)?;
        let target = std::fs::canonicalize(&requested)?;
        let best = store
            .repos
            .iter()
            .filter_map(|(slug, e)| {
                let root = std::fs::canonicalize(&e.path).ok()?;
                target
                    .starts_with(&root)
                    .then(|| (root, slug.clone(), e.project_name(slug), e.path.clone()))
            })
            .max_by_key(|(root, ..)| root.components().count());
        anyhow::Ok(best.map(|(_, slug, name, path)| (slug, name, path)))
    })
    .await;
    match found {
        Ok(Ok(Some((slug, name, path)))) => {
            serde_json::json!({ "status": "ok", "slug": slug, "name": name, "path": path })
        }
        Ok(Ok(None)) => {
            serde_json::json!({
                "status": "error",
                "message": "the project was not found in the registry after the add"
            })
        }
        Ok(Err(e)) => {
            tracing::warn!(error = %format!("{e:#}"), "could not read back the added project");
            serde_json::json!({ "status": "error", "message": "repo registry unreadable" })
        }
        Err(e) => {
            tracing::warn!(error = %e, "the project.add read-back task did not finish");
            serde_json::json!({ "status": "error", "message": "repo registry unreadable" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_git_identity_asks_for_it() {
        let printed = format!("Error: {}\n", dispatch::GIT_IDENTITY_MISSING);
        let reply = failed_reply(&cli_message(printed.as_bytes()));
        assert_eq!(reply["status"], "error");
        assert_eq!(reply["needs"], "gitIdentity");

        let other = failed_reply("this folder does not exist: /x");
        assert_eq!(other["message"], "this folder does not exist: /x");
        assert!(other.get("needs").is_none(), "{other}");
    }

    /// A folder with one child folder `sub` and one file `token.txt`, the registry path in
    /// `sub`, and the folder's text with a final separator.
    fn folder_with_a_file() -> (tempfile::TempDir, PathBuf, String) {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::create_dir(dir.path().join("sub")).expect("a folder");
        std::fs::write(dir.path().join("token.txt"), b"x").expect("a file");
        let registry = dir.path().join("sub").join("repos.toml");
        let folder = format!("{}{}", dir.path().display(), std::path::MAIN_SEPARATOR);
        (dir, registry, folder)
    }

    #[tokio::test]
    async fn dir_list_lists_files_only_when_asked() {
        let (_dir, registry, folder) = folder_with_a_file();

        let plain = serde_json::json!({ "path": folder });
        let plain = dir_list_reply(&plain, &registry, VaultCaller::Operator).await;
        assert_eq!(plain["status"], "ok", "{plain}");
        assert!(plain.get("files").is_none(), "{plain}");
        assert!(plain.get("more_files").is_none(), "{plain}");

        let asked = serde_json::json!({ "path": folder, "files": true });
        let reply = dir_list_reply(&asked, &registry, VaultCaller::Operator).await;
        assert_eq!(reply["files"], serde_json::json!(["token.txt"]), "{reply}");
        assert_eq!(reply["more_files"], 0, "{reply}");
        assert_eq!(reply["entries"][0]["name"], "sub", "{reply}");
    }

    #[tokio::test]
    async fn dir_list_gives_a_bearer_folders_only() {
        let (_dir, registry, folder) = folder_with_a_file();
        let asked = serde_json::json!({ "path": folder, "files": true });
        let reply = dir_list_reply(&asked, &registry, VaultCaller::Bearer).await;
        assert_eq!(reply["status"], "ok", "{reply}");
        assert!(reply.get("files").is_none(), "{reply}");
        assert!(reply.get("more_files").is_none(), "{reply}");
        assert_eq!(reply["entries"][0]["name"], "sub", "{reply}");
    }
}
