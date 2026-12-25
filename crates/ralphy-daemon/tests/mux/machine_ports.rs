//! The `ports` view of the `machine` channel's `detail` level: the listening
//! sockets of this machine, read from the native table.

use std::time::Duration;

use ralphy_daemon::protocol::{self, Frame};
use serde_json::{json, Value};

use crate::support::{connect, next_inner, open, serve};

const CHANNEL: u32 = 1;
/// The sockets are read when the view opens; room for a loaded machine.
const ONE_READ: Duration = Duration::from_secs(8);

/// The rows of the first `machine.detail` frame within `within` that has any.
async fn rows_of(ws: &mut crate::support::Ws, within: Duration) -> Option<Vec<Value>> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let inner = next_inner(ws, CHANNEL, left).await?;
        let Ok(Frame::Command(pushed)) = protocol::decode(&inner) else {
            continue;
        };
        if pushed.verb != "machine.detail" {
            continue;
        }
        let rows = pushed.payload.get("rows").and_then(Value::as_array);
        let rows = rows.cloned().unwrap_or_default();
        if !rows.is_empty() {
            return Some(rows);
        }
    }
}

/// The row of `port` and `protocol`.
fn row_of<'a>(rows: &'a [Value], protocol: &str, port: u16) -> &'a Value {
    rows.iter()
        .find(|row| row["port"] == port && row["protocol"] == protocol)
        .expect("a row of the port")
}

#[tokio::test]
async fn machine_ports_reach_the_page() {
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let port = held.local_addr().expect("the bound address").port();
    let connected = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect to it");
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind a local UDP port");
    let udp_port = udp.local_addr().expect("the bound address").port();
    let daemon = serve().await;
    let mut ws = connect(&daemon).await;
    let fields = json!({ "level": "detail", "view": "ports" });
    open(&mut ws, CHANNEL, "machine", fields).await;

    let rows = rows_of(&mut ws, ONE_READ).await.expect("a frame of ports");
    let row = row_of(&rows, "tcp", port);
    assert_eq!(row["port"], port, "{row}");
    assert_eq!(row["reach"], "this_machine", "{row}");
    assert!(row["belongs_to"]["kind"].is_string(), "{row}");
    assert_eq!(row["connections"], 1, "the one of this test: {row}");
    assert!(
        row["memory"].as_u64().is_some_and(|bytes| bytes > 0),
        "{row}"
    );
    assert_eq!(row["system"], false, "a program of a person: {row}");
    assert_eq!(row["pid"], std::process::id(), "{row}");
    let own = std::env::current_exe().expect("this test has a program file");
    let name = own.file_name().and_then(|name| name.to_str());
    let path = row["path"].as_str().map(std::path::Path::new);
    let shown = path.and_then(|path| path.file_name()?.to_str());
    assert_eq!(shown, name, "{row}");

    let row = row_of(&rows, "udp", udp_port);
    assert_eq!(row["pid"], std::process::id(), "{row}");
    assert!(row["connections"].is_null(), "{row}");
    // The RPC service listens on every Windows.
    #[cfg(windows)]
    assert_eq!(row_of(&rows, "tcp", 135)["system"], true, "{rows:?}");
    drop((connected, held, udp));
}
