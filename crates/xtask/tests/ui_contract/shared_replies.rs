//! Every message type the UI reads has a shared reply file.

use super::*;

/// Message types with no shared reply file. Measured on 4e092da4 + the
/// registry verbs: 51 registry verbs + 30 UI routes + 10 pushes = 91 types, 9
/// of them covered. `file.stat` and `tree.size` add 2 types and 2 reply
/// files. The removal of the `ws-command` and `ws-tree` routes takes 2 UI
/// routes away: 28 UI routes, 78 types without a reply. The removal of the
/// `ws-session` route takes 1 more: 27 UI routes, 77 types without a reply.
/// The attention panel stopped reading `GET /api/telegram`, so its two reply
/// files (`api-telegram`, `api-telegram-main`) went away: 79. Settings →
/// Telegram reads `GET /api/telegram` again, with its reply file: 78. Settings
/// → Telegram sets the bot up instead: `api-telegram` loses its reader and
/// its file, and the three setup routes come with theirs: 79. The verb
/// `file.preview` comes with its reply file, and its route `/preview/*` is
/// not a type: it serves files. `/api/file/bytes` is not a type either: it
/// serves the bytes of a file. `/api/shell-env` is not a type: only `ralphy doctor` reads it.
/// The Worktrees modal reads `worktree.list` from its reply file: 77.
/// Counting rules are in [`message_types`]. A new type starts with a shared
/// reply; a new reply file lowers this number. `api-neighbor` and
/// `api-neighbors` came with their reply files: 77. `/api/sessions/screen` is
/// not a type: it serves the text of a screen. `/api/daemon/stop` is not a type
/// either: it answers with a status only, and only `ralphy daemon stop` sends it.
const UNSHARED_BASELINE: usize = 77;

/// Replies a CLI command prints for the daemon to read: the fixture is the contract between
/// the command and the daemon's Rust tests, so no page reads it and the daemon serves no
/// such type.
const CLI_REPLIES: &[&str] = &["quota.read", "quota.read--locked"];

#[test]
fn message_types_without_a_shared_reply_match_the_baseline() {
    let root = workspace_root();
    let types = message_types(
        &read(&root.join("crates/ralphy-daemon/src/dispatch/verb.rs")),
        &router_text(&root),
        &routes_production_text(&root),
        &production_text(&root, "crates/ralphy-daemon/src/mux/kinds"),
    );
    let covered = covered(&root);

    let served: Vec<&&str> = CLI_REPLIES
        .iter()
        .filter(|name| types.contains(**name))
        .collect();
    assert!(
        served.is_empty(),
        "these CLI replies are message types the daemon serves: {served:?}"
    );

    let stray: Vec<&String> = covered
        .difference(&types)
        .filter(|name| !CLI_REPLIES.contains(&name.as_str()))
        .collect();
    assert!(
        stray.is_empty(),
        "these fixtures name no message type the daemon serves: {stray:?}"
    );

    let tests = ui_test_text(&root);
    let orphans: Vec<String> = fixture_names(&root)
        .into_iter()
        .filter(|name| !CLI_REPLIES.contains(&name.as_str()))
        .filter(|name| !tests.contains(&format!("fixture(\"{name}\")")))
        .collect();
    assert!(
        orphans.is_empty(),
        "no ui-tests/*.test.mjs reads these fixtures: {orphans:?}"
    );

    let unshared: Vec<&String> = types.difference(&covered).collect();
    assert_eq!(
        unshared.len(),
        UNSHARED_BASELINE,
        "message types without a shared reply changed. A new verb, route or push \
         starts with a fixture; when a fixture is added, lower UNSHARED_BASELINE. \
         Without a reply: {unshared:?}"
    );
}

#[test]
fn message_type_scan_finds_verbs_routes_and_pushes() {
    let dispatch = r#"
    pub fn from_query(value: &str) -> Option<BranchMode> {
        match value {
            "new" => Some(BranchMode::New),
            _ => None,
        }
    }
    pub fn from_query(value: &str) -> Option<Verb> {
        match value {
            "a.b" => Some(Verb::A),
            "c.d" => Some(Verb::C),
            _ => None,
        }
    }
"#;
    let routes = r#"Router::new()
        .route("/api/x", get(x))
        .route(
            "/api/x",
            put(y),
        )
        .route("/api/peer/y", post(z))
        .route("/preview/{token}/{*path}", get(f))"#;
    let pushes = r#"send("tree.dirty"); send("tree.failed"); let n = "not.a.push";"#;
    let channels = r#"send_command_on(out, 0, "e.f", body);
        send_command_on(
            &mut out,
            seq,
            "g.h",
        );
        send("not.a.frame");"#;
    let found: Vec<String> = message_types(dispatch, routes, pushes, channels)
        .into_iter()
        .collect();
    assert_eq!(
        found,
        [
            "a.b",
            "api-x",
            "c.d",
            "e-f",
            "g-h",
            "tree.dirty",
            "tree.failed"
        ]
    );

    let root = workspace_root();
    let dispatch = read(&root.join("crates/ralphy-daemon/src/dispatch/verb.rs"));
    let routes = router_text(&root);
    let pushes = routes_production_text(&root);
    assert!(verbs(&dispatch).len() >= 40, "the verb scan is blind");
    assert!(ui_routes(&routes).len() >= 20, "the route scan is blind");
    assert!(push_types(&pushes).len() >= 5, "the push scan is blind");
    let channels = production_text(&root, "crates/ralphy-daemon/src/mux/kinds");
    assert!(
        channel_frames(&channels).contains("machine-meter"),
        "the channel frame scan is blind"
    );
}

/// The message types the UI reads:
/// - verbs: the string keys of `Verb::from_query` in `dispatch/verb.rs`;
/// - routes: the `.route("…")` paths of the router without `/api/peer/*`
///   (daemon to daemon), `/preview/*` (the files of a document, which the
///   UI does not read), `/api/file/bytes` and `/api/sessions/screen` (raw
///   bytes or text, not a reply) and `/api/daemon/stop` (a status only), one
///   type per path, named without the leading `/` and with `/` as `-`;
/// - pushes: the `<word>.dirty`, `<word>.failed`, `session-open`,
///   `session-size` and `session-end` literals of the routes' production code;
/// - channel frames: the verb literal of each `send_command_on(.., "<verb>", ..)`
///   in the production code of `mux/kinds/`, named with `.` as `-`.
fn message_types(dispatch: &str, routes: &str, pushes: &str, channels: &str) -> BTreeSet<String> {
    let mut all = verbs(dispatch);
    all.extend(ui_routes(routes));
    all.extend(push_types(pushes));
    all.extend(channel_frames(channels));
    all
}

fn verbs(dispatch: &str) -> BTreeSet<String> {
    let head = "fn from_query(value: &str) -> Option<Verb>";
    let start = dispatch
        .find(head)
        .expect("dispatch/verb.rs has Verb::from_query");
    let body = dispatch.split_at(start).1;
    let end = body
        .find("_ => None")
        .expect("from_query ends with `_ => None`");
    let arm = Regex::new(r#""([^"]+)"\s*=>\s*Some\("#).expect("a valid regex");
    arm.captures_iter(body.split_at(end).0)
        .map(|c| c[1].to_string())
        .collect()
}

fn ui_routes(routes: &str) -> BTreeSet<String> {
    let route = Regex::new(r#"\.route\(\s*"([^"]+)""#).expect("a valid regex");
    route
        .captures_iter(routes)
        .map(|c| c[1].to_string())
        .filter(|path| {
            !path.starts_with("/api/peer/")
                && !path.starts_with("/preview/")
                && path != "/api/file/bytes"
                && path != "/api/shell-env"
                && path != "/api/sessions/screen"
                && path != "/api/daemon/stop"
        })
        .map(|path| path.trim_start_matches('/').replace('/', "-"))
        .collect()
}

fn push_types(text: &str) -> BTreeSet<String> {
    let push =
        Regex::new(r#""([a-z_]+\.dirty|[a-z_]+\.failed|session-open|session-size|session-end)""#)
            .expect("a valid regex");
    push.captures_iter(text).map(|c| c[1].to_string()).collect()
}

fn channel_frames(text: &str) -> BTreeSet<String> {
    let frame = Regex::new(r#"send_command_on\([^")]*"([^"]+)""#).expect("a valid regex");
    frame
        .captures_iter(text)
        .map(|c| c[1].replace('.', "-"))
        .collect()
}

/// The text the router's paths are in: `routes.rs` builds the router, and each
/// area module under `routes/` registers its own routes.
fn router_text(root: &Path) -> String {
    let routes = read(&root.join("crates/ralphy-daemon/src/routes.rs"));
    format!(
        "{routes}
{}",
        routes_production_text(root)
    )
}

/// The production text of every file under `crates/ralphy-daemon/src/routes/`.
fn routes_production_text(root: &Path) -> String {
    production_text(root, "crates/ralphy-daemon/src/routes")
}

/// The production text of every `.rs` file under `dir`, relative to the root.
fn production_text(root: &Path, dir: &str) -> String {
    let mut files = Vec::new();
    collect_rs(&root.join(dir), &mut files);
    files.sort();
    files
        .iter()
        .map(|f| production(&read(f)).to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The message types with a fixture: a name without its `--<variant>`.
fn covered(root: &Path) -> BTreeSet<String> {
    fixture_names(root)
        .into_iter()
        .map(|name| match name.split_once("--") {
            Some((kind, _variant)) => kind.to_owned(),
            None => name,
        })
        .collect()
}

fn ui_test_text(root: &Path) -> String {
    let dir = root.join("crates/ralphy-daemon/ui-tests");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))
        .expect("this test needs the call to succeed")
        .map(|entry| {
            entry
                .map_err(|e| format!("reading an entry of {}: {e}", dir.display()))
                .expect("this test needs the call to succeed")
                .path()
        })
        .filter(|p| p.to_string_lossy().ends_with(".test.mjs"))
        .collect();
    files.sort();
    files.iter().map(|f| read(f)).collect::<Vec<_>>().join("\n")
}
