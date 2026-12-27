use super::*;

fn spec() -> NudgeSpec {
    NudgeSpec {
        distro: "Ubuntu-22.04".into(),
        unit: "ralphy-daemon.service".into(),
    }
}

#[test]
fn nudge_argv_is_exact() {
    assert_eq!(
        nudge_argv(&spec()),
        vec![
            "wsl.exe",
            "-d",
            "Ubuntu-22.04",
            "-e",
            "systemctl",
            "--user",
            "start",
            "ralphy-daemon.service",
        ]
    );
}

/// The nudger never waits: spawning a process that outlives the call must return
/// immediately, not block for the child's lifetime.
#[cfg(windows)]
#[test]
fn nudge_never_waits() {
    // `ping -n 4` runs ~3 s and, unlike `timeout /t`, does not refuse a
    // redirected stdin — `spawn_detached` gives the child `Stdio::null()`, and a
    // child that exits instantly would let a `.wait()` implementation pass.
    let argv = vec![
        "ping".to_owned(),
        "-n".to_owned(),
        "4".to_owned(),
        "127.0.0.1".to_owned(),
    ];
    let t0 = std::time::Instant::now();
    spawn_detached(&argv).expect("ping is present on every Windows host");
    let elapsed = t0.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "spawn_detached returned in {elapsed:?} — it must not wait on the child"
    );

    // The oracle only holds if that child really does outlive the call: prove it
    // by running the SAME argv to completion and showing it takes far longer.
    let t1 = std::time::Instant::now();
    let status = std::process::Command::new("ping")
        .args(["-n", "4", "127.0.0.1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("ping must run");
    let waited = t1.elapsed();
    assert!(status.success(), "the control child must exit cleanly");
    assert!(
        waited > std::time::Duration::from_secs(2),
        "the control child ran for {waited:?} — too short to distinguish waiting \
         from not waiting, so the assertion above proves nothing"
    );
}

/// Off Windows there is no `wsl.exe`, so the nudge is a legible refusal.
#[cfg(not(windows))]
#[test]
fn nudge_off_windows_refuses() {
    let err = spawn_detached(&nudge_argv(&spec())).expect_err("must refuse off Windows");
    assert!(
        err.to_string()
            .contains("only available from a Windows host"),
        "got: {err}"
    );
}

/// The encoding `wsl.exe` actually emits on a build that ignores `WSL_UTF8`:
/// UTF-16LE with a BOM. Read as UTF-8 this is mostly NUL bytes, and every distro
/// name would be missed — which would report a running distro as stopped.
#[test]
fn utf16_output_decodes() {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in "Ubuntu-22.04\r\n".encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    assert!(running_contains(&decode_wsl_output(&bytes), "Ubuntu-22.04"));
}

/// The encoding a build that honours `WSL_UTF8` emits. Plain UTF-8 carries no
/// NUL, which is exactly what the detection keys on.
#[test]
fn utf8_output_decodes() {
    let bytes = b"Ubuntu-22.04\nDebian\n";
    assert!(running_contains(&decode_wsl_output(bytes), "Debian"));
}

/// A name matches whole and case-insensitively, as `wsl.exe -d` resolves one.
/// Substring matching would let the shorter name claim the longer distro and
/// report a stopped `Ubuntu-22.04` as running.
#[test]
fn a_running_distro_matches_whole_and_case_insensitively() {
    let listed = "Ubuntu-22.04\r\n";
    assert!(running_contains(listed, "ubuntu-22.04"));
    assert!(!running_contains(listed, "Ubuntu"));
    assert!(!running_contains(listed, "Ubuntu-22.04-test"));
}

/// `--list --running` prints nothing when no distro is running (and exits
/// non-zero, which is why the status is not the signal). Empty must read as
/// "not running", never as a match.
#[test]
fn empty_output_lists_nothing() {
    for listed in ["", "\r\n", "\u{feff}\r\n"] {
        assert!(
            !running_contains(listed, "Ubuntu-22.04"),
            "empty output matched: {listed:?}"
        );
    }
}

/// The question must be answerable without waking anything. `--list --running`
/// is a management command, so running it here cannot start a distro — asserted
/// by the argv this test pins, since a `-e` form would have created a session.
// pin: reading a distro's liveness never starts it —
// a started session is not visible to the read, so only its argv shows it.
#[cfg(windows)]
#[test]
fn distro_liveness_answers_without_starting_anything() {
    let before = is_distro_running("Ubuntu-22.04");
    // A host with no WSL at all is a legitimate CI shape: the error is what the
    // caller degrades to "unknown" on, so either outcome is a pass here.
    if let Ok(running) = before {
        assert_eq!(
            is_distro_running("Ubuntu-22.04").expect("a second read must also answer"),
            running,
            "the liveness read changed the thing it measures"
        );
    }
    assert!(
        !is_distro_running("no-such-distro-9d3f").unwrap_or(false),
        "a distro that does not exist can never be running"
    );

    // The reads above cannot see a started session, so the argv is pinned.
    let src = include_str!("../nudge.rs");
    let body = src
        .split_at(
            src.find("pub fn is_distro_running(")
                .expect("is_distro_running must exist"),
        )
        .1;
    let body = body
        .split_once("\n}")
        .expect("is_distro_running must end")
        .0;
    assert!(
        body.contains(r#".args(["--list", "--running", "--quiet"])"#),
        "the liveness read must be the management listing: {body}"
    );
    assert!(
        !body.contains(r#""-e""#) && !body.contains(r#""-d""#),
        "the liveness read must not open a session in a distro: {body}"
    );
}

/// Runs long only as the child of the test after this one.
#[test]
fn a_child_that_is_slow_to_end() {
    if std::env::var_os(SLOW_CHILD).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(20));
    }
}

const SLOW_CHILD: &str = "RALPHY_TEST_SLOW_CHILD";

#[test]
fn a_listing_that_does_not_end_is_stopped() {
    let mut cmd = std::process::Command::new(std::env::current_exe().expect("this test's exe"));
    cmd.args(["--exact", "peer::nudge::tests::a_child_that_is_slow_to_end"]);
    let quick = output_of(cmd, std::time::Duration::from_secs(60)).expect("it ends");
    assert!(String::from_utf8_lossy(&quick).contains("1 passed"));

    let mut cmd = std::process::Command::new(std::env::current_exe().expect("this test's exe"));
    cmd.args(["--exact", "peer::nudge::tests::a_child_that_is_slow_to_end"]);
    cmd.env(SLOW_CHILD, "1");
    let late = output_of(cmd, std::time::Duration::from_millis(300)).expect_err("it is slow");
    assert_eq!(late.to_string(), "no answer in 300ms");
}

/// Off Windows the question has no answer, and the caller must get an error to
/// degrade to "unknown" rather than a `false` that would read as "stopped".
#[cfg(not(windows))]
#[test]
fn distro_liveness_off_windows_refuses() {
    let err = is_distro_running("Ubuntu-22.04").expect_err("must refuse off Windows");
    assert!(err.to_string().contains("Windows host"), "got: {err}");
}

#[test]
fn keepalive_argv_is_exact() {
    assert_eq!(
        keepalive_argv(&spec()),
        vec!["wsl.exe", "-d", "Ubuntu-22.04", "-e", "sleep", "infinity"]
    );
}

/// One handle per distro: a second `ensure` while the first child still runs
/// must spawn nothing, and a child that has exited holds nothing, so it is
/// replaced. Driven with local children so the registry's own logic is what is
/// tested, not WSL — a `Keepalives` of this test's own, never the process-wide
/// one, so parallel tests cannot see each other's handles.
#[cfg(windows)]
#[test]
fn a_keepalive_is_held_once_per_distro_and_replaced_once_dead() {
    let held = Keepalives(Mutex::new(HashMap::new()));
    let store = tempfile::tempdir().expect("scratch store");
    let store = store.path();
    let none = |_pid: u32| false;

    // A long-lived child stands in for `sleep infinity` (see `nudge_never_waits`
    // for why `ping`).
    let long = || child(&["ping", "-n", "31", "127.0.0.1"]);
    assert!(held
        .ensure_with("distro-a", store, none, long)
        .expect("first spawn"));
    assert!(
        !held
            .ensure_with("distro-a", store, none, || panic!(
                "must not spawn a second keepalive"
            ))
            .expect("second ensure"),
        "a live keepalive must be reused"
    );
    // Another distro is another handle.
    assert!(held
        .ensure_with("distro-b", store, none, long)
        .expect("other distro"));

    // A child that exits at once is a dead handle: the next ensure replaces it.
    let mut short = child(&["cmd", "/c", "exit", "0"]).expect("short child");
    short.wait().expect("short child exits");
    held.0
        .lock()
        .expect("registry lock")
        .insert("distro-c".into(), Held::Spawned(short));
    assert!(
        held.ensure_with("distro-c", store, none, long)
            .expect("respawn"),
        "an exited keepalive must be replaced"
    );

    end_pings(&held);
}

/// A keepalive outlives the daemon that spawned it. The next daemon starts with
/// an empty registry, so it must find the running one through the pid file and
/// adopt it, not start a second `wsl.exe`.
#[cfg(windows)]
#[test]
fn a_keepalive_left_by_a_previous_daemon_is_adopted_not_doubled() {
    let store = tempfile::tempdir().expect("scratch store");
    let store = store.path();
    let long = || child(&["ping", "-n", "31", "127.0.0.1"]);

    let previous = Keepalives(Mutex::new(HashMap::new()));
    assert!(previous
        .ensure_with("Ubuntu-22.04", store, |_| false, long)
        .expect("the previous daemon spawns"));
    let left_pid = match previous
        .0
        .lock()
        .expect("registry lock")
        .get("Ubuntu-22.04")
    {
        Some(Held::Spawned(c)) => c.id(),
        _ => panic!("the previous daemon holds the child it spawned"),
    };

    let next = Keepalives(Mutex::new(HashMap::new()));
    let is_left = |pid: u32| pid == left_pid;
    assert!(
        !next
            .ensure_with("Ubuntu-22.04", store, is_left, || panic!(
                "must adopt, not spawn"
            ))
            .expect("the next daemon adopts"),
        "a running keepalive named by the pid file must be adopted"
    );
    // Adopted, and still held on the next ensure.
    assert!(!next
        .ensure_with("Ubuntu-22.04", store, is_left, || panic!(
            "must stay adopted"
        ))
        .expect("second ensure"));

    end_pings(&previous);
}

/// A pid file that names no running keepalive (it exited, or the pid now runs
/// something else) adopts nothing: a new keepalive is spawned and recorded.
#[cfg(windows)]
#[test]
fn a_pid_file_naming_no_keepalive_is_replaced() {
    let store = tempfile::tempdir().expect("scratch store");
    let store = store.path();
    let file = keepalive_pid_file(store, "Ubuntu-22.04");
    std::fs::write(&file, "4242").expect("seeding a stale pid file");

    let held = Keepalives(Mutex::new(HashMap::new()));
    assert!(held
        .ensure_with(
            "Ubuntu-22.04",
            store,
            |_| false,
            || child(&["ping", "-n", "31", "127.0.0.1"])
        )
        .expect("spawns"));
    let spawned_pid = match held.0.lock().expect("registry lock").get("Ubuntu-22.04") {
        Some(Held::Spawned(c)) => c.id(),
        _ => panic!("a stale pid file must not be adopted"),
    };
    assert_eq!(
        std::fs::read_to_string(&file).expect("reading the pid file"),
        spawned_pid.to_string(),
        "the new keepalive's pid replaces the stale one"
    );

    end_pings(&held);
}

#[test]
fn a_distro_name_is_reduced_to_a_safe_file_name() {
    assert_eq!(
        keepalive_pid_file(Path::new("store"), "Ubuntu-22.04"),
        Path::new("store").join("keepalive-Ubuntu-22.04.pid")
    );
    assert_eq!(
        keepalive_pid_file(Path::new("store"), "../a b"),
        Path::new("store").join("keepalive-.._a_b.pid")
    );
}

#[cfg(windows)]
fn child(args: &[&str]) -> Result<Child> {
    use std::process::{Command, Stdio};
    Ok(Command::new(args[0])
        .args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?)
}

/// End the pings a test spawned; adopted pids are not the test's to end.
#[cfg(windows)]
fn end_pings(held: &Keepalives) {
    for (_, h) in held.0.lock().expect("registry lock").drain() {
        if let Held::Spawned(mut c) = h {
            c.kill().expect("the test ping is still running");
            c.wait().expect("the killed ping is reaped");
        }
    }
}

/// Off Windows the keepalive is the same refusal the nudge is.
#[cfg(not(windows))]
#[test]
fn keepalive_off_windows_refuses() {
    let err = keepalives()
        .ensure(&spec())
        .expect_err("must refuse off Windows");
    assert!(
        err.to_string()
            .contains("only available from a Windows host"),
        "got: {err}"
    );
}
