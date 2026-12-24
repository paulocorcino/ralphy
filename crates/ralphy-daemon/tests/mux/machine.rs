//! The `machine` channel: the CPU and memory of this daemon's machine.

use std::time::Duration;

use ralphy_daemon::protocol::{self, Frame};

use crate::support::{connect, next_closed, next_inner, open, serve, Closed, Ws};

const CHANNEL: u32 = 1;

/// The `daemons` of the next `machine.meter` frame on `CHANNEL` within `within`.
async fn next_meter(ws: &mut Ws, within: Duration) -> Option<Vec<serde_json::Value>> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let inner = next_inner(ws, CHANNEL, left).await?;
        if let Ok(Frame::Command(pushed)) = protocol::decode(&inner) {
            if pushed.verb == "machine.meter" {
                return pushed.payload.get("daemons")?.as_array().cloned();
            }
        }
    }
}

/// A page socket with a `machine` channel open at the `meter` level.
async fn meter_socket() -> (crate::support::Daemon, Ws) {
    let daemon = serve().await;
    let mut ws = connect(&daemon).await;
    open(
        &mut ws,
        CHANNEL,
        "machine",
        serde_json::json!({ "level": "meter" }),
    )
    .await;
    (daemon, ws)
}

#[tokio::test]
async fn a_meter_channel_gets_the_local_entry_at_once() {
    let (_daemon, mut ws) = meter_socket().await;
    let daemons = next_meter(&mut ws, Duration::from_secs(1))
        .await
        .expect("a meter frame within 1 s of the open");
    assert_eq!(daemons.len(), 1, "one entry, this daemon: {daemons:?}");
    assert_eq!(daemons[0]["daemon"], "local");
    assert_eq!(daemons[0]["state"], "live");
}

#[tokio::test]
async fn a_meter_channel_gets_a_frame_per_reading() {
    let (_daemon, mut ws) = meter_socket().await;
    let first = next_meter(&mut ws, Duration::from_secs(6))
        .await
        .expect("the first meter frame");
    let second = next_meter(&mut ws, Duration::from_secs(8))
        .await
        .expect("a second meter frame after the next reading");
    let at = |daemons: &[serde_json::Value]| daemons[0]["at"].as_u64().expect("`at` is a number");
    let (first_at, second_at) = (at(&first), at(&second));
    assert!(
        second_at >= first_at + 4_000,
        "the second frame is the reading 5 s on: {first_at} then {second_at}"
    );
}

#[tokio::test]
async fn a_machine_open_with_an_unknown_level_is_refused() {
    let daemon = serve().await;
    let mut ws = connect(&daemon).await;
    open(
        &mut ws,
        CHANNEL,
        "machine",
        serde_json::json!({ "level": "other" }),
    )
    .await;
    let closed = next_closed(&mut ws, Duration::from_secs(5)).await;
    assert_eq!(
        closed,
        Some(Closed {
            channel: u64::from(CHANNEL),
            reason: "refused".to_owned(),
        })
    );
}
