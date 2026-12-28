//! Test helper child driven by `tests/session_roundtrip.rs` (and, via the WS
//! route override, `tests/sessions/session_ws.rs`) through `CARGO_BIN_EXE_*`. It stands in
//! for a real agent CLI so the session manager and its transport can be exercised
//! against a live PTY child with no installed/logged-in agent — portable on
//! Windows and Unix, no shell-script children (house convention).
//!
//! Behavior:
//! - On start: set raw input, then print `CWD:<current_dir>` then `READY` — the
//!   first proves the child was spawned in the session's working directory.
//! - A 50ms poll thread reads [`terminal_size::terminal_size`] and prints
//!   `SIZE <cols>x<rows>` on the first read and on every change, so a PTY resize
//!   is observable from the captured output.
//! - The main loop reads stdin lines: `quit` exits 0; `exit <n>` exits with code
//!   n; `spawn-grandchild` spawns a
//!   copy of itself in `sleep` mode inheriting this stdout (the pipe write-end
//!   stays open after the direct child dies, so only a process-tree kill reaches
//!   EOF); `osc52 <payload>` emits the clipboard-write escape
//!   `ESC ] 52 ; c ; <payload> BEL` a vendor TUI uses (pass `?` or `!` for the
//!   read and clear forms a terminal must refuse);
//!   `env <NAME>` prints `ENV:<NAME>=<value>` and `argv` prints
//!   `ARGV:<args…>` — the only way a test can observe the environment and the
//!   command line the launcher actually gave the child, rather than the spec it
//!   built; `argv-file <path>` writes that `ARGV:` line to `<path>` and prints
//!   `ARGV-FILE:<ok|error>`, for an argv too long to read back off the console
//!   (the Windows console wraps a long line and repaints a character at the edge);
//!   `flood <kib>` writes about that many KiB of colored numbered lines,
//!   redrawing the last three after every twenty with a cursor-up (a TUI redraw
//!   that is right at one width only) and ends with `FLOOD-DONE <bytes>`; any
//!   other line echoes as `GOT:<line>`.
//! - `--version` prints `2.1.312 (Claude Code)` and exits, as Claude Code does;
//!   when `SESSION_TEST_CHILD_VERSION` is set it prints that text instead.
//! - `container-client <file>` mode stands in for a `docker` that runs
//!   `exec -it`: it writes `client start <args…>`, then `client alive` every 5 ms
//!   and `client typed <bytes>` for its input to `<file>`, so a test sees when it
//!   ended. A line `quit` ends it.
//! - `sleep` mode sleeps ~60s — the grandchild that holds stdout open.

#![expect(
    clippy::print_stdout,
    reason = "a test helper child: the parent test reads what it prints"
)]

use std::io::{Read, Write};
use std::time::Duration;

/// Prefix of the startup line carrying the child's working directory.
pub const CWD_MARKER: &str = "CWD:";
/// Prefix of the line echoing a received stdin line.
pub const GOT_MARKER: &str = "GOT:";
/// Prefix of the line reporting one environment variable (`ENV:<NAME>=<value>`).
pub const ENV_MARKER: &str = "ENV:";
/// Prefix of the line reporting the child's own argv (`ARGV:<a> <b> …`).
pub const ARGV_MARKER: &str = "ARGV:";
/// Prefix of the line answering `argv-file <path>` (`ARGV-FILE:ok`).
pub const ARGV_FILE_MARKER: &str = "ARGV-FILE:";
/// Prefix of the line reporting the current terminal size (`SIZE <cols>x<rows>`).
pub const SIZE_MARKER: &str = "SIZE";

#[expect(
    clippy::too_many_lines,
    reason = "one arm per command a test types; the arms share the read loop"
)]
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    // Answered like Claude Code, so a daemon that reads the version of the
    // program a console runs picks the exec hook form.
    if mode == "--version" {
        let text = std::env::var("SESSION_TEST_CHILD_VERSION")
            .unwrap_or_else(|_| "2.1.312 (Claude Code)".to_owned());
        println!("{text}");
        return;
    }
    if mode == "sleep" {
        std::thread::sleep(Duration::from_secs(60));
        return;
    }

    if mode == "container-client" {
        // A file that cannot be written fails the test that reads it.
        match container_client() {
            Ok(()) | Err(_) => return,
        }
    }

    // Raw BEFORE `READY`: a test sends its 0x03 as soon as it reads `READY`,
    // and on Linux a 0x03 that reaches the PTY while `ISIG` is still on becomes
    // SIGINT instead of a byte this loop reads.
    configure_raw_input();
    let cwd = std::env::current_dir().map_or_default(|p| p.display().to_string());
    println!("{CWD_MARKER}{cwd}");
    println!("READY");
    flush_stdout();

    // Poll the terminal size every 50ms and print it on change, so a resize made
    // through the PTY master shows up in the captured stream.
    std::thread::spawn(|| {
        let mut last: Option<(u16, u16)> = None;
        loop {
            if let Some((terminal_size::Width(cols), terminal_size::Height(rows))) =
                terminal_size::terminal_size()
            {
                if last != Some((cols, rows)) {
                    last = Some((cols, rows));
                    println!("{SIZE_MARKER} {cols}x{rows}");
                    flush_stdout();
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });

    let stdin = std::io::stdin();
    let mut line = Vec::new();
    for byte in stdin.lock().bytes() {
        let Ok(byte) = byte else {
            break;
        };
        if byte == 0x03 {
            println!("INTERRUPTED:ETX");
            flush_stdout();
            #[expect(
                clippy::disallowed_methods,
                reason = "a test helper child reports to its test by its exit code"
            )]
            std::process::exit(130);
        }
        if !matches!(byte, b'\r' | b'\n') {
            line.push(byte);
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let command = String::from_utf8_lossy(&line).into_owned();
        line.clear();
        match command.as_str() {
            other if other == "quit" || other.starts_with("exit ") => {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "a test helper child reports to its test by its exit code"
                )]
                std::process::exit(exit_code(other));
            }
            "spawn-grandchild" => {
                // A grandchild inheriting our stdout keeps the PTY slave open after
                // we die, so a plain direct-child kill would leave the reader
                // blocked — only a tree kill reaches EOF.
                if let Ok(exe) = std::env::current_exe() {
                    // Nothing waits for it, and a failed start times the test out.
                    match std::process::Command::new(exe).arg("sleep").spawn() {
                        Ok(_) | Err(_) => {}
                    }
                }
            }
            "argv" => {
                let args: Vec<String> = std::env::args().skip(1).collect();
                println!("{ARGV_MARKER}{}", args.join(" "));
                flush_stdout();
            }
            other if other.starts_with("argv-file ") => {
                let path = other.split_at("argv-file ".len()).1.trim();
                let args: Vec<String> = std::env::args().skip(1).collect();
                let line = format!("{ARGV_MARKER}{}", args.join(" "));
                match std::fs::write(path, line) {
                    Ok(()) => println!("{ARGV_FILE_MARKER}ok"),
                    Err(e) => println!("{ARGV_FILE_MARKER}error {e}"),
                }
                flush_stdout();
            }
            other if other.starts_with("flood ") => {
                let kib = other
                    .split_at("flood ".len())
                    .1
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(0);
                // A write error means the PTY is closed, and the test is over.
                match flood(kib) {
                    Ok(()) | Err(_) => {}
                }
            }
            other if other.starts_with("osc52 ") => {
                // Emit a clipboard-write escape the way a vendor TUI does, so a
                // browser test can drive the real path: child -> PTY -> daemon
                // scrollback -> socket -> xterm's parser. The argument is the
                // already-base64 payload, or `?`/`!` to exercise the read and
                // clear forms the UI must refuse.
                let payload = other.split_at("osc52 ".len()).1.trim();
                print!("\x1b]52;c;{payload}\x07");
                flush_stdout();
            }
            other if other.starts_with("env ") => {
                let name = other.split_at("env ".len()).1.trim();
                // An unset variable prints an EMPTY value rather than nothing, so
                // a test can tell "not set" from "the child never answered".
                let value = std::env::var(name).unwrap_or_default();
                println!("{ENV_MARKER}{name}={value}");
                flush_stdout();
            }
            other => {
                println!("{GOT_MARKER}{other}");
                flush_stdout();
            }
        }
    }
}

/// The `container-client` mode.
fn container_client() -> std::io::Result<()> {
    let mut args = std::env::args().skip(2);
    let file = args.next().unwrap_or_default();
    let args: Vec<String> = args.collect();
    configure_raw_input();
    note(&file, &format!("client start {}", args.join(" ")))?;
    println!("READY");
    flush_stdout();
    let alive = file.clone();
    std::thread::spawn(move || {
        while note(&alive, "client alive").is_ok() {
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let mut line = Vec::new();
    for byte in std::io::stdin().lock().bytes() {
        let byte = byte?;
        note(&file, &format!("client typed {byte}"))?;
        line.push(byte);
        // A Unix terminal gives the Enter key as a line feed.
        if line.ends_with(b"quit\r") || line.ends_with(b"quit\n") {
            break;
        }
    }
    Ok(())
}

/// Add `line` to `file`, which other processes write to.
fn note(file: &str, line: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    file.write_all(format!("{line}\n").as_bytes())
}

/// The exit code of `quit` (0) or `exit <n>` (n; 1 when n is not a number).
fn exit_code(command: &str) -> i32 {
    command
        .strip_prefix("exit ")
        .map_or(0, |n| n.trim().parse().unwrap_or(1))
}

/// Flush stdout. A failure means the PTY is closed, and then the test is over.
fn flush_stdout() {
    // A flush error means the PTY is closed, and the test is over.
    match std::io::stdout().flush() {
        Ok(()) | Err(_) => {}
    }
}

/// Width of one flood line, in characters, before the line break.
const FLOOD_LINE_WIDTH: usize = 70;
/// Lines between two cursor-up redraws.
const FLOOD_REDRAW_EVERY: usize = 20;

/// One numbered line, padded to [`FLOOD_LINE_WIDTH`], in one of seven colors.
fn flood_line(n: usize) -> String {
    let text = format!("{:<width$}", format!("LINE {n} "), width = FLOOD_LINE_WIDTH);
    format!(
        "[3{}m{text}[0m
",
        n % 7 + 1
    )
}

/// Write about `kib` KiB of numbered lines. After every [`FLOOD_REDRAW_EVERY`]
/// lines the cursor goes up three lines and those three are written again.
fn flood(kib: usize) -> std::io::Result<()> {
    let target = kib * 1024;
    let mut written = 0usize;
    let mut n = 0usize;
    let mut chunk = String::new();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    while written < target {
        n += 1;
        chunk.push_str(&flood_line(n));
        if n.is_multiple_of(FLOOD_REDRAW_EVERY) {
            chunk.push_str("[3A");
            for again in n - 2..=n {
                chunk.push_str(&flood_line(again));
            }
        }
        if chunk.len() >= 4096 {
            written += chunk.len();
            out.write_all(chunk.as_bytes())?;
            out.flush()?;
            chunk.clear();
        }
    }
    written += chunk.len();
    out.write_all(chunk.as_bytes())?;
    writeln!(out, "FLOOD-DONE {written}")?;
    out.flush()
}

/// Put the tty in the raw-ish mode a real vendor TUI uses: no echo, no line
/// buffering, and — the point of this — no signal generation, so the ETX byte the
/// daemon forwards arrives as a byte the read loop can see instead of being turned
/// into SIGINT (and a `^C` echo) by the line discipline, which killed this child
/// before it ever reached its stdin. `OPOST` is deliberately left on: the tests
/// read the output as lines.
#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "FFI: tcgetattr/tcsetattr on the test child's stdin"
)]
fn configure_raw_input() {
    // SAFETY: `attrs` is a zeroed termios that tcgetattr fills before it is
    // read or passed back; both calls take the stdin descriptor this process owns.
    unsafe {
        let mut attrs: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(libc::STDIN_FILENO, &raw mut attrs) != 0 {
            return;
        }
        attrs.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
        // Non-canonical reads return as soon as one byte is there, never on a timer.
        attrs.c_cc[libc::VMIN] = 1;
        attrs.c_cc[libc::VTIME] = 0;
        let _: libc::c_int = libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const attrs);
    }
}

#[cfg(not(any(unix, windows)))]
fn configure_raw_input() {}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "FFI: GetConsoleMode/SetConsoleMode on the test child's stdin"
)]
fn configure_raw_input() {
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT,
        ENABLE_PROCESSED_INPUT, STD_INPUT_HANDLE,
    };

    // SAFETY: the handle comes from GetStdHandle and `mode` is a valid out
    // pointer; a failed GetConsoleMode leaves the console as it was.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(input, &raw mut mode) != 0 {
            let raw = mode & !(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT);
            let _: i32 = SetConsoleMode(input, raw);
        }
    }
}
