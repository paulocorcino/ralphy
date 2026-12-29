use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::*;

const FORGE: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
const ANVIL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA0";

/// Records a replacement where `forge` and `anvil` have the new line or not.
fn record(store: &Path, forge_is_ready: bool, anvil_is_ready: bool) {
    let lines = |name: &str, new_line: bool| {
        let old_line_removed = false;
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        serde_json::json!({
            "name": name, "proven": new_line.then_some(now), "old_line_removed": old_line_removed,
        })
    };
    let hosts = serde_json::json!({
        FORGE: lines("forge", forge_is_ready),
        ANVIL: lines("anvil", anvil_is_ready),
    });
    let record = serde_json::json!({
        "version": 1, "new": "0011223344556677", "hosts": hosts, "old_bodies": [],
    });
    std::fs::create_dir_all(store.join("ssh")).unwrap();
    let file = store.join("ssh").join("peer-key-replacement.json");
    std::fs::write(file, record.to_string()).unwrap();
}

fn host(id: &str) -> PeerDescriptor {
    let described = crate::peer::DaemonDescription {
        daemon_id: Some(id.to_owned()),
        name: Some("host".to_owned()),
        avatar: None,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: crate::peer::PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some("host-tok".to_owned()),
    };
    let mut host = crate::peer::paired_descriptor(&described, "host", 7402, None).unwrap();
    host.tunnel.as_mut().unwrap().uses_peer_key = true;
    host
}

fn is_up(id: &str) -> Asked {
    Asked::TunnelIsUp(Box::new(host(id)))
}

/// The tunnel of another host comes up while the run that the first one asked for works.
#[test]
fn one_key_replacement_runs_at_a_time() {
    for (ready_after, runs_after) in [(true, 1), (false, 2)] {
        let store = tempfile::tempdir().unwrap();
        record(store.path(), false, false);
        let replacement = KeyReplacement::of(store.path().to_owned());
        let runs = AtomicUsize::new(0);
        let (begun, has_begun) = mpsc::channel();
        let (go_on, may_go_on) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let (replacement, runs) = (&replacement, &runs);
            scope.spawn(move || {
                replacement.ask(is_up(FORGE), &|store| {
                    if runs.fetch_add(1, Ordering::SeqCst) == 0 {
                        begun.send(()).unwrap();
                        may_go_on.recv_timeout(Duration::from_secs(20)).unwrap();
                    }
                    record(store, true, ready_after);
                    Ok(())
                });
            });
            has_begun.recv_timeout(Duration::from_secs(20)).unwrap();
            replacement.ask(is_up(ANVIL), &|_| panic!("two runs at a time"));
            go_on.send(()).unwrap();
        });
        // A host that the run did not reach gets one more, after it.
        assert_eq!(runs.load(Ordering::SeqCst), runs_after);
    }
}

/// The tunnel of `forge` drops often, and no run reaches it.
#[test]
fn a_host_waits_before_it_asks_for_another_run() {
    let store = tempfile::tempdir().unwrap();
    record(store.path(), false, false);
    let mut replacement = KeyReplacement::of(store.path().to_owned());
    let runs = AtomicUsize::new(0);
    let run = |_: &Path| {
        runs.fetch_add(1, Ordering::SeqCst);
        bail!("it did not answer")
    };
    // The run at the start is not one that this host asked for.
    for (asked, runs_after) in [
        (Asked::AtStart, 1),
        (is_up(FORGE), 2),
        (is_up(FORGE), 2),
        (is_up(ANVIL), 3),
    ] {
        replacement.ask(asked, &run);
        assert_eq!(runs.load(Ordering::SeqCst), runs_after);
    }
    replacement.pause = Duration::ZERO;
    replacement.ask(is_up(FORGE), &run);
    assert_eq!(runs.load(Ordering::SeqCst), 4, "the pause ended");
}

#[test]
fn a_run_starts_only_for_a_replacement_that_waits() {
    let store = tempfile::tempdir().unwrap();
    let replacement = KeyReplacement::of(store.path().to_owned());
    let has_work = |asked| {
        let ended = HashMap::new();
        !replacement.with_work(&[asked], &ended).unwrap().is_empty()
    };
    assert!(!has_work(Asked::AtStart) && !has_work(is_up(FORGE)));

    record(store.path(), false, true);
    assert!(has_work(Asked::AtStart) && has_work(is_up(FORGE)));
    assert!(!has_work(is_up(ANVIL)), "it has the new line already");
    // The operator's own key signs in there.
    let mut own = host(LOCAL);
    assert!(
        has_work(Asked::TunnelIsUp(Box::new(own.clone()))),
        "not seen yet"
    );
    own.tunnel.as_mut().unwrap().uses_peer_key = false;
    assert!(!has_work(Asked::TunnelIsUp(Box::new(own))));

    let pointer = r#"{"version":1,"current":"0011223344556677"}"#;
    std::fs::write(store.path().join("ssh").join("peer-key.json"), pointer).unwrap();
    assert!(has_work(is_up(ANVIL)), "its old line is still there");
    assert!(!has_work(Asked::TunnelIsUp(Box::new(host(LOCAL)))));
}

const LOCAL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";

#[test]
fn a_run_that_hangs_is_ended() {
    let program = std::env::current_exe().unwrap();
    let start = |args: &[&str]| {
        let folder = std::env::temp_dir();
        dispatch::dispatch(
            &dispatch::ProcessSpawner,
            program.as_os_str(),
            args,
            &folder,
            None,
        )
        .unwrap()
    };
    let (code, said) = end_within(start(&["--list"]), Duration::from_secs(60)).unwrap();
    assert!(
        code == Some(0) && said.contains("a_run_that_hangs"),
        "{said}"
    );

    let hangs = "peer::tunnel::tests::tunnel_stand_in";
    let child = start(&["--ignored", "--exact", hangs]);
    let pid = child.pid().unwrap();
    let why = end_within(child, Duration::from_secs(1)).unwrap_err();
    assert!(why.to_string().contains("did not end in 1s"), "{why}");
    let until = Instant::now() + Duration::from_secs(20);
    while ralphy_proc_util::pid::pid_is_alive(pid) {
        assert!(Instant::now() < until, "the command still runs");
        std::thread::sleep(Duration::from_millis(50));
    }
}
