//! The log follow of a container.

use std::fmt::Write as _;
use std::time::Duration;

use futures_util::stream::BoxStream;
use futures_util::StreamExt as _;
use ralphy_containers::{Engine, EngineError, Limits, LogLine, LogStream};
use serde_json::json;

use crate::{Fake, PATIENCE};

type Follow = BoxStream<'static, Result<Vec<LogLine>, EngineError>>;

async fn connect(fake: &Fake) -> Engine {
    let limits = Limits {
        call: Duration::from_secs(1),
        tunnel_health: PATIENCE,
        ..Limits::default()
    };
    fake.connect(&limits).await.expect("it connects")
}

/// The next `count` lines.
async fn lines(follow: &mut Follow, count: usize) -> Vec<LogLine> {
    let read = async {
        let mut lines = Vec::new();
        while lines.len() < count {
            let news = follow.next().await.expect("the follow goes on");
            lines.extend(news.expect("the engine answers"));
        }
        lines
    };
    let read = tokio::time::timeout(PATIENCE, read).await;
    read.expect("the lines come in time")
}

#[tokio::test]
async fn a_log_follow_starts_at_the_last_500_lines() {
    let fake = Fake::new("docker", "1.44").with_logs();
    let mut printed = String::new();
    for n in 1..=600 {
        writeln!(printed, "out line {n}").expect("a string takes text");
    }
    fake.print(printed.as_bytes());
    let engine = connect(&fake).await;
    let mut follow = engine.follow_logs(&"a".repeat(64), false, None);
    let old = lines(&mut follow, 500).await;
    assert_eq!(old.len(), 500);
    assert_eq!(old[0].text, "line 101");

    fake.print(b"err \xffnew\nout last\n");
    let new = lines(&mut follow, 2).await;
    let wanted = json!([
        { "stream": "stderr", "text": "\u{fffd}new" },
        { "stream": "stdout", "text": "last" },
    ]);
    assert_eq!(json!(new), wanted);
}

#[tokio::test]
async fn a_log_follow_starts_at_5000_lines_at_most() {
    let fake = Fake::new("docker", "1.44").with_logs();
    let printed: Vec<String> = (1..=5_100).map(|n| format!("out line {n}\n")).collect();
    fake.print(printed.concat().as_bytes());
    let engine = connect(&fake).await;
    for (asked, first) in [(2_000, "line 3101"), (1_000_000, "line 101")] {
        let mut follow = engine.follow_logs(&"a".repeat(64), false, Some(asked));
        assert_eq!(lines(&mut follow, 1).await[0].text, first, "{asked}");
    }
}

#[tokio::test]
async fn a_log_line_has_its_time_when_it_is_asked() {
    let fake = Fake::new("docker", "1.44").with_logs();
    fake.print(b"part one \nout two\nend\n");
    let engine = connect(&fake).await;
    let mut follow = engine.follow_logs(&"a".repeat(64), true, None);
    let line = LogLine {
        stream: LogStream::Stdout,
        at: Some("2026-12-20T10:00:00.123456789Z".to_owned()),
        text: "one two".to_owned(),
    };
    assert_eq!(lines(&mut follow, 1).await, [line]);
    let end = tokio::time::timeout(PATIENCE, follow.next()).await;
    assert_eq!(end, Ok(None), "the container ended");
}

#[tokio::test]
async fn a_quiet_container_of_podman_is_followed() {
    let fake = Fake::new("podman", "1.40").with_logs();
    let engine = connect(&fake).await;
    let mut follow = engine.follow_logs(&"c".repeat(64), false, None);
    // The client gives up a call with no headers after 2 s, by the limit here.
    let quiet = tokio::time::timeout(Duration::from_millis(2_500), follow.next()).await;
    assert!(quiet.is_err(), "nothing is printed yet: {quiet:?}");
    fake.print(b"out hello\n");
    assert_eq!(lines(&mut follow, 1).await[0].text, "hello");
}
