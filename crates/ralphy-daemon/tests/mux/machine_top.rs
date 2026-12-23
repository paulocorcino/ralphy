//! The `top` view of the `machine` channel's `detail` level: the heaviest
//! processes of this machine, read from the native process table.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ralphy_daemon::protocol::{self, Command, Frame};
use serde_json::{json, Value};

use crate::support::{
    close, connect, next_closed, next_inner, open, send_on, serve, Closed, Written, Ws,
};

const CHANNEL: u32 = 1;
/// The table is read every 5 s: a frame with rows comes within one read.
const ONE_READ: Duration = Duration::from_secs(6);
/// Two reads, the first one that has rates, with room for a loaded machine.
const TWO_READS: Duration = Duration::from_secs(20);
const READ_LINE: &str = "machine: the process table is read";

/// The next `machine.detail` frame on `CHANNEL` within `within`.
async fn next_detail(ws: &mut Ws, within: Duration) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let inner = next_inner(ws, CHANNEL, left).await?;
        if let Ok(Frame::Command(pushed)) = protocol::decode(&inner) {
            if pushed.verb == "machine.detail" {
                return Some(pushed.payload);
            }
        }
    }
}

/// The next frame within `within` whose rows are read and for which `done` holds.
async fn next_rows(
    ws: &mut Ws,
    within: Duration,
    done: impl Fn(&Value, &[Value]) -> bool,
) -> Value {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let frame = next_detail(ws, left)
            .await
            .expect("a top frame with its rows in time");
        if frame
            .get("rows")
            .and_then(Value::as_array)
            .is_some_and(|rows| done(&frame, rows))
        {
            return frame;
        }
    }
}

async fn top_page(daemon: &crate::support::Daemon, sort: &str) -> Ws {
    let mut ws = connect(daemon).await;
    let fields = json!({ "level": "detail", "view": "top", "sort": sort });
    open(&mut ws, CHANNEL, "machine", fields).await;
    ws
}

async fn send_sort(ws: &mut Ws, sort: &str) {
    let command = Command {
        id: 0,
        verb: "sort".to_owned(),
        payload: json!({ "sort": sort }),
    };
    send_on(ws, CHANNEL, &protocol::encode(&Frame::Command(command))).await;
}

/// The `memory` of each row; a row whose memory is unknown is `None`.
fn memories(frame: &Value) -> Vec<Option<u64>> {
    let rows = frame["rows"].as_array().into_iter().flatten();
    rows.map(|row| row["memory"].as_u64()).collect()
}

/// Whether the rows go from the most memory to the least, the unknown last.
fn by_memory(frame: &Value) -> bool {
    let memories = memories(frame);
    memories.windows(2).all(|pair| match *pair {
        [Some(a), Some(b)] => a >= b,
        [None, Some(_)] => false,
        _ => true,
    })
}

// The table is read on a blocking thread of the runtime: only a global
// subscriber sees its line. nextest runs each test in its own process.
#[tokio::test]
async fn the_top_view_reads_the_table_only_while_held() {
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_max_level(tracing::Level::DEBUG)
        .with_ansi(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the one global subscriber");
    let daemon = serve().await;
    let opened = Instant::now();
    let mut ws = top_page(&daemon, "cpu").await;

    let frame = next_rows(&mut ws, ONE_READ, |_, rows| !rows.is_empty()).await;
    assert!(opened.elapsed() <= ONE_READ, "{:?}", opened.elapsed());
    let rows = frame["rows"].as_array().map_or(0, Vec::len);
    assert!(rows <= 10, "at most 10 rows: {rows}");
    assert!(written.lines_with(READ_LINE) >= 1, "the table was read");

    close(&mut ws, CHANNEL).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let reads = written.lines_with(READ_LINE);
    assert!(
        !written.more_lines_with(READ_LINE, reads, ONE_READ).await,
        "the table is read after the view closed"
    );
}

/// Busy threads, one per CPU, until the guard drops: this process is among
/// the heaviest by CPU.
struct Busy(Arc<AtomicBool>);

impl Busy {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cpus = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        for _ in 0..cpus {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut n = 0_u64;
                while !stop.load(Ordering::Relaxed) {
                    n = std::hint::black_box(n.wrapping_add(1));
                }
            });
        }
        Self(stop)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[tokio::test]
async fn a_top_row_names_its_process() {
    let _busy = Busy::start();
    let daemon = serve().await;
    let mut ws = top_page(&daemon, "cpu").await;
    let me = u64::from(std::process::id());
    let is_me = |row: &Value| row["pid"].as_u64() == Some(me);

    let frame = next_rows(&mut ws, TWO_READS, |_, rows| rows.iter().any(is_me)).await;

    let rows = frame["rows"].as_array().expect("the rows are read");
    let row = rows.iter().find(|row| is_me(row)).expect("this process");
    let name = row["name"].as_str().expect("this process has a name");
    assert!(!name.is_empty(), "{row}");
    match row["path"].as_str() {
        Some(path) => assert!(!path.is_empty(), "{row}"),
        None => assert!(row["unknown"]["path"].is_string(), "{row}"),
    }
    for key in ["owner", "cpu", "memory", "io"] {
        if let Some(text) = row[key].as_str() {
            assert!(!text.is_empty(), "{key}: {row}");
        }
        if row[key].is_null() {
            assert!(row["unknown"][key].is_string(), "{key}: {row}");
        }
    }
}

#[tokio::test]
async fn a_sort_frame_changes_the_order() {
    let daemon = serve().await;
    let mut ws = top_page(&daemon, "cpu").await;
    let frame = next_rows(&mut ws, TWO_READS, |_, rows| rows.len() > 1).await;
    assert_eq!(frame["sort"], "cpu", "{frame}");

    send_sort(&mut ws, "memory").await;
    let sorted = |frame: &Value, _: &[Value]| frame["sort"] != "cpu";
    let frame = next_rows(&mut ws, TWO_READS, sorted).await;
    assert_eq!(frame["sort"], "memory", "{frame}");
    assert!(by_memory(&frame), "by memory: {:?}", memories(&frame));

    send_sort(&mut ws, "colour").await;
    let read_at = frame["at"].as_u64();
    let later = |frame: &Value, _: &[Value]| frame["at"].as_u64() > read_at;
    let frame = next_rows(&mut ws, TWO_READS, later).await;
    assert_eq!(
        frame["sort"], "memory",
        "an unknown sort keeps the sort: {frame}"
    );
    assert!(by_memory(&frame), "by memory: {:?}", memories(&frame));

    let mut refused = connect(&daemon).await;
    let fields = json!({ "level": "detail", "view": "top", "sort": "colour" });
    open(&mut refused, CHANNEL, "machine", fields).await;
    assert_eq!(
        next_closed(&mut refused, Duration::from_secs(5)).await,
        Some(Closed {
            channel: u64::from(CHANNEL),
            reason: "refused".to_owned(),
        })
    );
}
