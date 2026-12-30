use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use super::*;

/// A daemon that gives `sessions` and `attention`, each a status and a body, to one request
/// for each.
fn asked(sessions: (u16, &str), attention: (u16, &str)) -> Checklist {
    let store = tempfile::tempdir().expect("a store");
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("the port").port();
    let args = ["daemon".to_owned(), format!("--port={port}")];
    ralphy_daemon::pidfile::write_in(store.path(), 1, Path::new("ralphy"), &args).expect("a pid");
    let mut list = Checklist::default();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("a request");
                let mut request = BufReader::new(stream.try_clone().expect("a reader"));
                let mut first = String::new();
                request.read_line(&mut first).expect("the request line");
                let mut line = String::new();
                while request.read_line(&mut line).expect("a header") > 2 {
                    line.clear();
                }
                let (status, body) = match first.split(' ').nth(1) {
                    Some("/api/sessions?local=1") => sessions,
                    Some("/api/attention?local=1") => attention,
                    other => panic!("no such route: {other:?}"),
                };
                write!(stream, "HTTP/1.0 {status} x\r\n\r\n{body}").expect("the reply");
            }
        });
        ask_the_daemon(store.path(), &mut list);
    });
    list
}

#[test]
fn a_fact_that_the_daemon_does_not_give_is_not_known() {
    let consoles = r#"[{"id":1,"agent_state":{"state":"working","since":"x"}},
        {"id":2,"agent_state":{"state":"waiting","since":"x"}},{"id":3},
        {"id":4,"agent_state":{"state":"done","since":"x"}}]"#;
    let new = asked((200, consoles), (200, r#"{"requests":[],"present":true}"#));
    assert_eq!((new.consoles, new.consoles_at_work), (Some(4), Some(2)));
    assert_eq!(new.consoles_silent, Some(1));
    assert_eq!(new.person_present, Some(true));

    let old = asked((404, ""), (200, r#"{"requests":[]}"#));
    assert_eq!((old.consoles, old.consoles_silent), (None, None));
    assert_eq!(old.person_present, None);
}

#[test]
fn a_run_that_cannot_be_read_makes_the_number_of_runs_unknown() {
    let repo = tempfile::tempdir().expect("a repo");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/r", &repo.path().display().to_string());
    let me = ralphy_run_snapshot::RunSnapshot {
        runid: "01LIVE".to_owned(),
        pid: std::process::id(),
        ..ralphy_run_snapshot::RunSnapshot::default()
    };
    ralphy_run_snapshot::write_atomic(repo.path(), &me).expect("a live run");
    assert_eq!(live_runs(&store), Some(1));
    let newer = ralphy_run_snapshot::snapshot_path(repo.path(), "01NEWER");
    std::fs::write(newer, "not a run this version reads").expect("a run");
    assert_eq!(live_runs(&store), None);
}
