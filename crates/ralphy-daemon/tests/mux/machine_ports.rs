//! The `ports` view of the `machine` channel's `detail` level: the listening
//! sockets of this machine, read from the native table.

use std::time::Duration;

use ralphy_daemon::protocol::{self, Frame};
use serde_json::{json, Value};

use crate::support::{connect, next_inner, open, serve};

const CHANNEL: u32 = 1;
/// The sockets are read when the view opens; room for a loaded machine.
const ONE_READ: Duration = Duration::from_secs(8);

/// The first row of a `machine.detail` frame within `within` on `port`.
async fn row_of(ws: &mut crate::support::Ws, port: u16, within: Duration) -> Option<Value> {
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
        if let Some(row) = rows.into_iter().find(|row| row["port"] == port) {
            return Some(row);
        }
    }
}

#[tokio::test]
async fn machine_ports_reach_the_page() {
    let held = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let port = held.local_addr().expect("the bound address").port();
    let daemon = serve().await;
    let mut ws = connect(&daemon).await;
    let fields = json!({ "level": "detail", "view": "ports" });
    open(&mut ws, CHANNEL, "machine", fields).await;

    let row = row_of(&mut ws, port, ONE_READ)
        .await
        .expect("a frame with the port this test listens on");
    assert_eq!(row["port"], port, "{row}");
    assert_eq!(row["reach"], "this_machine", "{row}");
    assert!(row["belongs_to"]["kind"].is_string(), "{row}");
    drop(held);
}
