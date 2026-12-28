//! The words of an engine about an error: in the reply to the page, and nowhere
//! else.

use std::path::Path;

use ralphy_containers::{EngineKind, EngineSearch, Limits, Programs, TunnelCommand};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::{json, Value};

use crate::detail::database;
use crate::live::{listen, next, DOCKER, PATIENCE};
use crate::lost::Lines;
use crate::page;
use crate::{Daemon, Fake, DAEMON_ID};

pub(crate) const WORDS: &str =
    "rootlessport listen tcp 127.0.0.1:59208: bind: address already in use";
/// The words of `wslc` for the same.
const WSLC: &str = "The port 59208 is taken.\nError code: WSAEADDRINUSE";
const LIST: &str = "/api/containers?local=1";

/// An engine that answers `path` with an error in its own words.
pub(crate) fn failing(path: &str) -> Fake {
    let words = json!({ "message": WORDS }).to_string();
    let status = path.replace("{id}", &database()) + "=500";
    let engine = Fake::new("docker", "1.44").with("--status", &status);
    engine.with("--says", &words)
}

fn daemon(engine: &Fake, auth: std::sync::Arc<AuthState>) -> Daemon {
    let search = EngineSearch::of([engine.place()], Daemon::patient(&Limits::default()));
    let client = TunnelCommand::new("no-client", [""; 0]);
    let programs = Programs::default().with(EngineKind::WslContainers, client);
    Daemon::searching(search.with_programs(programs), auth)
}

fn detail() -> String {
    let id = database();
    format!("/api/containers/detail?daemon={DAEMON_ID}&engine={DOCKER}&id={id}")
}

/// Every file of the store.
pub(crate) fn stored(folder: &Path) -> String {
    let files = std::fs::read_dir(folder).expect("the store reads");
    let read = |file: std::io::Result<std::fs::DirEntry>| {
        let path = file.expect("the store reads").path();
        if path.is_dir() {
            return stored(&path);
        }
        String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned()
    };
    files.map(read).collect()
}

#[test]
fn the_words_of_an_engine_are_in_the_reply_and_in_no_log() {
    Lines::of_every_thread(tracing::Level::TRACE, words_in_the_reply_only);
}

async fn words_in_the_reply_only(lines: Lines) {
    let start = json!({ "daemon": DAEMON_ID, "engine": DOCKER, "id": database() });
    let engine = Fake::new("docker", "1.44").with("--start-says", WSLC);
    let done = Daemon::of(&engine, AuthState::localhost());
    let (_, reply) = done
        .command("engine.container.start", start.clone(), None)
        .await;
    crate::golden::check("engine.container.start--port-in-use", reply, &[]);
    let audit = stored(done.store.path());
    assert!(audit.contains("engine.container.start"), "{audit}");
    let mut kept = audit;

    let rows = [
        ("/version", LIST.to_owned(), "/daemons/0/engines/0"),
        ("/containers/json", LIST.to_owned(), "/daemons/0/engines/0"),
        ("/containers/{id}/json", detail(), "/failure"),
    ];
    for (path, route, place) in rows {
        let engine = failing(path);
        let daemon = daemon(&engine, AuthState::localhost());
        let (_, reply) = daemon.get(&route, None).await;
        let failure = reply.pointer(place).expect("the reply has the failure");
        assert_eq!(failure["state"], "not-reachable", "{path}: {reply}");
        assert_eq!(failure["engine_text"], WORDS, "{path}: {reply}");
        kept += &stored(daemon.store.path());
    }

    let engine = failing("/containers/{id}/exec");
    let daemon = daemon(&engine, AuthState::localhost());
    let port = listen(&daemon).await;
    let shell = json!({ "engine": DOCKER, "container": database() });
    let open = json!({ "console": 1, "engine_shell": shell });
    let mut page = page::console(port, open).await;
    let end = next(&mut page, "session-end", PATIENCE).await;
    let end = end.expect("a refused launch is told why");
    assert_eq!(end.get("reason"), Some(&json!("refused")), "{end}");
    assert_eq!(end.get("engine_text"), Some(&json!(WORDS)), "{end}");
    kept += &stored(daemon.store.path());

    let log = lines.text();
    assert!(
        log.contains("the engine refused it with error 500"),
        "{log}"
    );
    for said in ["rootlessport", "59208", "WSAE"] {
        assert!(!log.contains(said), "{said} in the log: {log}");
        assert!(!kept.contains(said), "{said} in the store: {kept}");
    }
}

#[tokio::test]
async fn a_machine_client_gets_no_words_of_an_engine() {
    let token = "peer-token";
    let rows = [
        ("/version", LIST.to_owned()),
        ("/containers/{id}/json", detail()),
    ];
    for (path, route) in rows {
        let engine = failing(path);
        let policy = AuthPolicy::Bearer(token.to_owned());
        let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
        let (_, reply) = daemon(&engine, auth).get(&route, Some(token)).await;
        let reply: Value = reply;
        assert!(reply.to_string().contains("not-reachable"), "{reply}");
        assert!(!reply.to_string().contains("engine_text"), "{reply}");
    }
}
