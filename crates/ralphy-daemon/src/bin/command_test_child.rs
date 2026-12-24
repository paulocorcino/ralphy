//! Test helper child driven by `tests/command_ws.rs` through
//! `CARGO_BIN_EXE_command_test_child` (pointed at via `RALPHY_EXE_OVERRIDE`). It
//! stands in for the real `ralphy` exe a dispatched command would spawn, so the
//! `spawn` channel → ack → exit path can be exercised with a deterministic
//! exit code and no real run — portable on Windows and Unix, no shell-script
//! child (house convention).
//!
//! Behavior: read `RALPHY_TEST_EXIT_CODE` (default `0`), print stdout+stderr
//! markers, echoes its argv on stdout for the run-params test, and exit with that
//! code. When `RALPHY_TEST_ENV_DUMP`
//! names a path, first write the child's view of `RALPHY_DAEMON_TOKEN`,
//! `RALPHY_DAEMON_ID`, `RALPHY_TELEGRAM_TOKEN` and `RALPHY_EVENTS_TOKEN` there
//! (newline-separated) — one dump proving that no secret reached this child
//! AND that the dispatch-path `daemon_id` injection did.
//! `RALPHY_TEST_SLEEP_MS` delays the exit (lets a test drop the client mid-run);
//! `RALPHY_TEST_DONE_FILE` names a path the child writes `dispatch-done` to just
//! before exiting (a sentinel proving it ran to completion after a disconnect).
//! `RALPHY_TEST_READ_STDIN` makes it read its standard input to the end and
//! echo it as `dispatch-stdin: <text>`.
//! `RALPHY_TEST_GRANDCHILD_MS` first starts a copy of itself that inherits
//! stdout and stderr and sleeps that long: a grandchild that holds the output
//! pipe after this child exits.
//! `RALPHY_TEST_FLOOD_BYTES` makes it write that many `o` bytes to stdout and
//! `e` bytes to stderr, interleaved, and exit 0 with nothing else printed.
//! `RALPHY_TEST_FAILURE_LINE` is written as the last stderr line, with exit 1,
//! when the argv has `--failure-format json`.
//! `RALPHY_TEST_ECHO_FILE` names a path the child appends its `dispatch-argv:`
//! and `dispatch-cwd:` lines to, for a reply that does not carry its stdout.
//! `RALPHY_TEST_STDOUT_LINE` is printed as a line of its own on stdout, after
//! the argv: the JSON reply a `ralphy` command would print.
//! `RALPHY_TEST_EXIT_UNLESS_ARGV` makes it exit 255 with an `ssh` timeout line
//! on stderr, after it records its argv, unless the argv holds that text: an
//! `ssh` that reaches only one address.
//!
//! Called as `antigravity prepare-root`, it stands in for that subcommand and
//! decides by files in its working directory, not by the environment (one
//! test binary runs several repos at once, each in its own directory): it
//! always writes `prepare-root.ran`; with `prepare-root.fail` present it
//! prints an `Error: ` line and exits 1; with `prepare-root.noop` present it
//! exits 0 and writes nothing else; otherwise it writes
//! `antigravity-root/config/hooks.json` under `RALPHY_DAEMON_DIR`, where the
//! daemon looks for the owned root, and exits 0.
//!
//! Called as `quota read <agent> --format json`, it stands in for that
//! subcommand (`tests/quota_route.rs`): it sleeps `RALPHY_TEST_SLEEP_MS` (when
//! set), prints `RALPHY_TEST_QUOTA_LINE` (when set) and nothing else, and
//! exits 0.
//!
//! Called with `--version` as its only argument, it stands in for
//! `claude --version`: it writes the same env dump to
//! `RALPHY_TEST_VERSION_DUMP` (when set), sleeps `RALPHY_TEST_VERSION_SLEEP_MS`
//! (when set), prints `2.1.200 (Claude Code)` and exits 0. Its own dump path
//! keeps it apart from the hook child, which writes `RALPHY_TEST_ENV_DUMP`.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::exit,
    reason = "a test helper child: the parent test reads what it prints and its exit code"
)]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["antigravity", "prepare-root"] {
        prepare_root(write_antigravity_hooks);
    }
    if args == ["--version"] {
        claude_version();
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["quota", "read", _, "--format", "json"] = words.as_slice() {
        quota_read();
    }
    if let Ok(ms) = std::env::var("RALPHY_TEST_GRANDCHILD_MS") {
        let exe = std::env::current_exe().expect("locating this test child");
        // Not waited: the grandchild must outlive this child.
        #[expect(
            clippy::zombie_processes,
            reason = "the grandchild must outlive this child, so nothing waits for it"
        )]
        let _grandchild = grandchild_command(exe)
            .env_remove("RALPHY_TEST_GRANDCHILD_MS")
            .env("RALPHY_TEST_SLEEP_MS", ms)
            .spawn()
            .expect("starting the grandchild");
    }
    if let Some(bytes) = std::env::var("RALPHY_TEST_FLOOD_BYTES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        flood(bytes);
    }
    if let Ok(dump_path) = std::env::var("RALPHY_TEST_ENV_DUMP") {
        write_env_dump(&dump_path);
    }
    let code = std::env::var("RALPHY_TEST_EXIT_CODE")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    // Markers on BOTH streams: the merged-pipe test asserts the log carries each.
    println!("dispatch-stdout-marker");
    eprintln!("dispatch-stderr-marker");
    // Echo the argv so the run-params test can assert the composed flags reached
    // the child (proving `spawn_argv` → CLI end to end).
    echo_argv_and_cwd();
    if let Ok(line) = std::env::var("RALPHY_TEST_STDOUT_LINE") {
        println!("{line}");
    }
    if std::env::var_os("RALPHY_TEST_READ_STDIN").is_some() {
        use std::io::Read;
        let mut input = String::new();
        std::io::stdin()
            .read_to_string(&mut input)
            .expect("reading stdin");
        println!("dispatch-stdin: {input}");
    }
    if let Ok(line) = std::env::var("RALPHY_TEST_FAILURE_LINE") {
        failure_line(&args, &line);
    }
    println!("command_test_child exiting {code}");
    if let Ok(argv_file) = std::env::var("RALPHY_TEST_ARGV_FILE") {
        // One line per invocation: the count is how `tests/repos_rekey.rs`
        // proves the registrar was spawned exactly once per (slug, remote).
        // Written before the sleep, so a long-lived child (`tests/peer_tunnel.rs`
        // stands it in for `ssh`) records its argv at once.
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&argv_file)
            .expect("opening the argv log");
        writeln!(
            f,
            "{}",
            std::env::args().skip(1).collect::<Vec<_>>().join(" ")
        )
        .expect("appending to the argv log");
    }
    if let Ok(needle) = std::env::var("RALPHY_TEST_EXIT_UNLESS_ARGV") {
        exit_unless_argv(&args, &needle);
    }
    if let Some(ms) = std::env::var("RALPHY_TEST_SLEEP_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if let Ok(spec) = std::env::var("RALPHY_TEST_REGISTRY_REKEY") {
        // `<file>|<key>|<project>`: stand in for `ralphy daemon add`, which keeps
        // the key and sets the project identity — what the real CLI does through
        // `register_or_migrate`, which this child (no `ralphy-core`) cannot. The
        // key is a bare TOML key here (`[repos.path-abc]`).
        if let [file, key, project] = spec.splitn(3, '|').collect::<Vec<_>>()[..] {
            let text = std::fs::read_to_string(file).expect("reading the registry to re-key");
            let header = format!("[repos.{key}]");
            let with_project = text.replace(&header, &format!("{header}\nproject = \"{project}\""));
            std::fs::write(file, with_project).expect("writing the re-keyed registry");
        }
    }
    if let Ok(done_path) = std::env::var("RALPHY_TEST_DONE_FILE") {
        // Sentinel: proof the run reached completion despite a client disconnect.
        // Published by a rename: `fs::write` creates the file before it writes
        // the text, and a test polling in between read "" (Windows CI, #449).
        let staged = format!("{done_path}.tmp");
        std::fs::write(&staged, "dispatch-done").expect("writing the done sentinel");
        std::fs::rename(&staged, &done_path).expect("publishing the done sentinel");
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "a test helper child reports to its test by its exit code"
    )]
    std::process::exit(code);
}

/// Exit as an `ssh` that cannot reach its host, unless `args` hold `needle`.
fn exit_unless_argv(args: &[String], needle: &str) {
    if !args.join(" ").contains(needle) {
        eprintln!("ssh: connect to host 192.168.1.20 port 22: Connection timed out");
        #[expect(
            clippy::disallowed_methods,
            reason = "a test helper child reports to its test by its exit code"
        )]
        std::process::exit(255);
    }
}

/// The `prepare-root` stand-in described in the module docs; `write` writes
/// what the real command writes. Never returns.
#[expect(
    clippy::disallowed_methods,
    reason = "a test helper child reports to its test by its exit code"
)]
fn prepare_root(write: fn(&std::path::Path)) {
    let cwd = std::env::current_dir().expect("reading the working directory");
    std::fs::write(cwd.join("prepare-root.ran"), "").expect("writing prepare-root.ran");
    if cwd.join("prepare-root.fail").exists() {
        eprintln!("Error: autonomy is disabled by your administrator");
        std::process::exit(1);
    }
    if !cwd.join("prepare-root.noop").exists() {
        write(&cwd);
    }
    std::process::exit(0);
}

/// The hooks file of the owned Antigravity root, under `RALPHY_DAEMON_DIR`.
fn write_antigravity_hooks(_repo: &std::path::Path) {
    let store = std::env::var_os("RALPHY_DAEMON_DIR").expect("RALPHY_DAEMON_DIR names the store");
    let dir = std::path::PathBuf::from(store)
        .join("antigravity-root")
        .join("config");
    std::fs::create_dir_all(&dir).expect("creating the owned root");
    std::fs::write(dir.join("hooks.json"), "{}\n").expect("writing the hooks file");
}

/// Write this child's view of the daemon's secrets and of its daemon id to
/// `dump_path`, one `NAME=value` per line, `ABSENT` for an unset variable.
fn write_env_dump(dump_path: &str) {
    let token = std::env::var("RALPHY_DAEMON_TOKEN").unwrap_or_else(|_| "ABSENT".into());
    let daemon_id = std::env::var("RALPHY_DAEMON_ID").unwrap_or_else(|_| "ABSENT".into());
    let telegram = std::env::var("RALPHY_TELEGRAM_TOKEN").unwrap_or_else(|_| "ABSENT".into());
    let events = std::env::var("RALPHY_EVENTS_TOKEN").unwrap_or_else(|_| "ABSENT".into());
    std::fs::write(
        dump_path,
        format!(
            "RALPHY_DAEMON_TOKEN={token}\nRALPHY_DAEMON_ID={daemon_id}\n\
             RALPHY_TELEGRAM_TOKEN={telegram}\nRALPHY_EVENTS_TOKEN={events}"
        ),
    )
    .expect("writing the env dump");
}

/// Write `bytes` bytes of `o` to stdout and of `e` to stderr, in interleaved
/// 4 KiB chunks, then exit 0. Never returns.
#[expect(
    clippy::disallowed_methods,
    reason = "a test helper child reports to its test by its exit code"
)]
fn flood(bytes: usize) {
    use std::io::Write;
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let mut left = bytes;
    while left > 0 {
        let n = left.min(4096);
        out.write_all(&vec![b'o'; n]).expect("writing stdout");
        out.flush().expect("flushing stdout");
        err.write_all(&vec![b'e'; n]).expect("writing stderr");
        left -= n;
    }
    std::process::exit(0);
}

/// The `claude --version` stand-in described in the module docs. Never returns.
#[expect(
    clippy::disallowed_methods,
    reason = "a test helper child reports to its test by its exit code"
)]
fn claude_version() {
    if let Ok(dump_path) = std::env::var("RALPHY_TEST_VERSION_DUMP") {
        write_env_dump(&dump_path);
    }
    if let Some(ms) = std::env::var("RALPHY_TEST_VERSION_SLEEP_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    println!("2.1.200 (Claude Code)");
    std::process::exit(0);
}

/// The `ralphy quota read` stand-in described in the module docs. Never returns.
#[expect(
    clippy::disallowed_methods,
    reason = "a test helper child reports to its test by its exit code"
)]
fn quota_read() {
    if let Some(ms) = std::env::var("RALPHY_TEST_SLEEP_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if let Ok(line) = std::env::var("RALPHY_TEST_QUOTA_LINE") {
        println!("{line}");
    }
    std::process::exit(0);
}

/// Write `line` to stderr and exit 1 when `args` asks for a JSON failure.
#[expect(
    clippy::disallowed_methods,
    reason = "a test helper child reports to its test by its exit code"
)]
fn failure_line(args: &[String], line: &str) {
    if args.windows(2).any(|w| w == ["--failure-format", "json"]) {
        eprintln!("{line}");
        std::process::exit(1);
    }
}

/// Print the argv and the cwd, and append them to `RALPHY_TEST_ECHO_FILE` when set.
fn echo_argv_and_cwd() {
    let echo = format!(
        "dispatch-argv: {}
dispatch-cwd: {}
",
        std::env::args().skip(1).collect::<Vec<_>>().join(" "),
        std::env::current_dir().map_or_default(|path| path.display().to_string())
    );
    print!("{echo}");
    if let Ok(echo_file) = std::env::var("RALPHY_TEST_ECHO_FILE") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&echo_file)
            .and_then(|mut f| f.write_all(echo.as_bytes()))
            .expect("appending to the echo file");
    }
}

/// The grandchild's command. This child runs with no console, so on Windows a
/// console program it starts would get a new console window; `CREATE_NO_WINDOW`
/// keeps it hidden and still lets it inherit stdout and stderr.
fn grandchild_command(exe: std::path::PathBuf) -> std::process::Command {
    #[cfg_attr(not(windows), expect(unused_mut, reason = "only Windows sets a flag"))]
    let mut cmd = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
