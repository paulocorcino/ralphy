//! The `logs` level of the `containers` channel.

use std::time::Duration;

use ralphy_containers::{Limits, WatchTimes};
use ralphy_daemon::protocol::{self, Command, Frame};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::detail::{database, log_channel};
use crate::live::{next, only_events, serve, serve_places, wait_until, DOCKER, PATIENCE, QUIET};
use crate::page::Channel;
use crate::Fake;

const FRAME: usize = 64 * 1024;

/// The bytes and the lines of the next log frame.
pub(crate) async fn log_frame(channel: &mut Channel) -> (usize, Vec<Value>) {
    let read = async {
        loop {
            let message = channel.next().await.expect("the channel is open");
            let Message::Binary(bytes) = message.expect("the page socket reads") else {
                continue;
            };
            let frame = protocol::decode(&bytes).expect("a well-formed frame");
            let Frame::Command(Command { verb, payload, .. }) = frame else {
                continue;
            };
            assert_eq!(verb, "containers.log");
            let lines = payload.get("lines").and_then(Value::as_array).cloned();
            return (bytes.len(), lines.expect("a frame has lines"));
        }
    };
    let read = tokio::time::timeout(PATIENCE, read).await;
    read.expect("a log frame comes in time")
}

#[tokio::test]
async fn a_log_frame_holds_at_most_64_kib() {
    let engine = Fake::new("docker", "1.44").with_logs();
    // A letter of a terminal color is six bytes in the frame.
    let long = "\u{1b}é\"".repeat(30_000);
    let mut lines = vec!["x".repeat(1_000); 300];
    lines.push(long);
    lines.push("the end".to_owned());
    for line in &lines {
        engine.print(&format!("out {line}\n"));
    }
    let (_daemon, port) = serve([&engine], only_events()).await;
    let mut channel = log_channel(port, DOCKER, &database()).await;
    let (mut frames, mut text) = (Vec::new(), String::new());
    while !text.ends_with("the end") {
        let (size, lines) = log_frame(&mut channel).await;
        assert!(size <= FRAME, "a frame of {size} bytes");
        frames.push(size);
        text.extend(lines.iter().filter_map(|line| line["text"].as_str()));
    }
    assert_eq!(text, lines.concat(), "no letter is lost");
    let most = frames.iter().max().expect("there are frames");
    assert!(*most > FRAME - 2_000, "a full frame is full: {frames:?}");
}

#[tokio::test]
async fn closing_the_channel_ends_the_log_follow() {
    let engine = Fake::new("docker", "1.44").with_logs();
    engine.print("out hello\n");
    let (_daemon, port) = serve([&engine], only_events()).await;
    let mut channel = log_channel(port, DOCKER, &database()).await;
    log_frame(&mut channel).await;
    tokio::time::sleep(QUIET).await;
    assert!(engine.count("open") > engine.count("closed"), "it follows");
    channel.close_channel().await.expect("the socket is open");
    wait_until("each tunnel is closed", || {
        engine.count("open") == engine.count("closed")
    })
    .await;
}

#[tokio::test]
async fn lines_that_come_together_are_one_frame() {
    let engine = Fake::new("docker", "1.44").with_logs();
    engine.print("out one\nerr two\n");
    let (_daemon, port) = serve([&engine], only_events()).await;
    let mut channel = log_channel(port, DOCKER, &database()).await;
    let (_, lines) = log_frame(&mut channel).await;
    let wanted = [
        json!({ "stream": "stdout", "text": "one" }),
        json!({ "stream": "stderr", "text": "two" }),
    ];
    assert_eq!(lines, wanted);
}

#[tokio::test]
async fn a_follow_says_why_it_ends() {
    let gone = "f".repeat(64);
    let ended = Fake::new("docker", "1.44").with_logs();
    ended.print("out last\nend\n");
    let quiet = Fake::new("docker", "1.44").with("--silent-at", "/_ping=2");
    let quiet = quiet.with_logs();
    let limits = Limits {
        call: Duration::from_secs(2),
        watch: WatchTimes {
            load: Duration::from_millis(100),
            ..only_events()
        },
        ..Limits::default()
    };
    let id = database();
    let rows = [
        (&ended, DOCKER, &id, "ended"),
        (&ended, DOCKER, &gone, "no-container"),
        (&ended, "another", &id, "no-engine"),
        (&quiet, DOCKER, &id, "engine-lost"),
    ];
    for (fake, engine, id, reason) in rows {
        let (_daemon, port) = serve_places([fake.place()], &limits).await;
        let mut channel = log_channel(port, engine, id).await;
        let end = next(&mut channel, "containers.log.end", PATIENCE).await;
        assert_eq!(end, Some(json!({ "reason": reason })));
        let closed = tokio::time::timeout(PATIENCE, channel.next()).await;
        assert!(closed.is_ok(), "the channel ends after its last frame");
        assert_eq!(channel.closed_reason(), Some("done"));
    }
}

#[tokio::test]
async fn a_view_that_is_turned_off_ends_a_follow() {
    let engine = Fake::new("docker", "1.44").with_logs();
    engine.print("out hello\n");
    let times = WatchTimes {
        load: Duration::from_millis(100),
        ..only_events()
    };
    let (daemon, port) = serve([&engine], times).await;
    let mut channel = log_channel(port, DOCKER, &database()).await;
    log_frame(&mut channel).await;
    daemon.switch(false).await;
    let end = next(&mut channel, "containers.log.end", PATIENCE).await;
    assert_eq!(end, Some(json!({ "reason": "off" })));
}
