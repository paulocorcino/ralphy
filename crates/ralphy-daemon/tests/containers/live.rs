//! The `containers` channel of a page socket: the events and the load.

use std::time::{Duration, Instant};

use ralphy_containers::{Limits, Place, WatchTimes};
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::protocol::{self, Command, Frame};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::page::{self, Channel};
use crate::{Daemon, Fake, DAEMON_ID};

/// How long a test waits for something that must happen.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
/// How long a test waits for something that must not happen.
pub(crate) const QUIET: Duration = Duration::from_millis(800);
const NEVER: Duration = Duration::from_secs(3600);

const START: &str = r#"{"Type":"container","Action":"start","Actor":{"ID":"c1"}}"#;
const DIE: &str = r#"{"Type":"container","Action":"die","Actor":{"ID":"c1"}}"#;
const PULL: &str = r#"{"Type":"image","Action":"pull","Actor":{"ID":"busybox:1.37"}}"#;

/// The ID in the fixture `docker`.
pub(crate) const DOCKER: &str = "11111111-2222-4333-8444-555555555555";

/// Times where only the event stream speaks.
pub(crate) fn only_events() -> WatchTimes {
    WatchTimes {
        group: Duration::from_millis(300),
        load: NEVER,
        limited: NEVER,
        ping: NEVER,
        reopen: Duration::from_millis(50),
    }
}

/// A daemon on a port, whose watch has the times `watch`.
pub(crate) async fn serve<const N: usize>(engines: [&Fake; N], watch: WatchTimes) -> (Daemon, u16) {
    let limits = Limits {
        // An unused tunnel closes soon, so its end is in the log.
        idle: Duration::from_millis(300),
        watch,
        ..Limits::default()
    };
    serve_within(engines, &limits).await
}

async fn serve_within<const N: usize>(engines: [&Fake; N], limits: &Limits) -> (Daemon, u16) {
    serve_places(engines.map(Fake::place), limits).await
}

pub(crate) async fn serve_places<const N: usize>(
    places: [Place; N],
    limits: &Limits,
) -> (Daemon, u16) {
    let daemon = Daemon::with_limits(places, AuthState::localhost(), limits);
    let port = listen(&daemon).await;
    (daemon, port)
}

/// The port where `daemon` answers.
pub(crate) async fn listen(daemon: &Daemon) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("bind a local port");
    let port = listener.local_addr().expect("read the address").port();
    let router = daemon.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.expect("serve the test") });
    port
}

pub(crate) async fn list_channel(port: u16) -> Channel {
    let socket = page::connect(port).await;
    Channel::open(socket, "containers", json!({ "level": "list" })).await
}

/// The payload of the next `verb` on `channel` within `within`.
pub(crate) async fn next(channel: &mut Channel, verb: &str, within: Duration) -> Option<Value> {
    let read = async {
        loop {
            let message = channel.next().await?.expect("the page socket reads");
            let Message::Binary(bytes) = message else {
                continue;
            };
            let frame = protocol::decode(&bytes).expect("a well-formed frame");
            if let Frame::Command(Command {
                verb: said,
                payload,
                ..
            }) = frame
            {
                if said == verb {
                    return Some(payload);
                }
            }
        }
    };
    tokio::time::timeout(within, read).await.ok().flatten()
}

/// The next load of `daemon`: the loads of the others come at any time.
pub(crate) async fn next_load_of(channel: &mut Channel, daemon: &str) -> Option<Value> {
    let read = async {
        loop {
            let load = next(channel, "containers.load", PATIENCE).await?;
            if load.get("daemon").and_then(Value::as_str) == Some(daemon) {
                return Some(load);
            }
        }
    };
    tokio::time::timeout(PATIENCE, read).await.ok().flatten()
}

pub(crate) async fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < until, "not in time: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A channel whose engine is watched, with the frame of the opening read.
pub(crate) async fn watched(engine: &Fake, port: u16) -> Channel {
    let mut channel = list_channel(port).await;
    let opened = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert_eq!(
        opened,
        Some(json!({ "daemon": DAEMON_ID, "engine": DOCKER }))
    );
    wait_until("the event stream is open", || engine.count("streaming") > 0).await;
    channel
}

#[tokio::test]
async fn events_within_the_window_make_one_dirty_frame() {
    let engine = Fake::new("docker", "1.44");
    let (_daemon, port) = serve([&engine], only_events()).await;
    let mut channel = watched(&engine, port).await;

    for events in [&[START, DIE, PULL][..], &[START]] {
        engine.say(events);
        let frame = next(&mut channel, "containers.dirty", PATIENCE).await;
        let wanted = json!({ "daemon": DAEMON_ID, "engine": DOCKER });
        assert_eq!(frame, Some(wanted), "{events:?}");
        let more = next(&mut channel, "containers.dirty", QUIET).await;
        assert_eq!(more, None, "one frame for {events:?}");
    }
}

#[tokio::test]
async fn with_no_page_the_engine_gets_no_call() {
    let engine = Fake::new("docker", "1.44");
    let times = WatchTimes {
        load: Duration::from_millis(100),
        ping: Duration::from_millis(100),
        ..only_events()
    };
    let (_daemon, port) = serve([&engine], times).await;
    // A page that does not show the engines is not a subscriber.
    let _other = page::changes(port).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(engine.log(), "", "no page shows the engines");

    let mut channel = watched(&engine, port).await;
    wait_until("the load is sampled", || engine.asked("/stats") > 2).await;
    channel.close_channel().await.expect("the socket is open");
    wait_until("each tunnel is closed", || {
        engine.count("open") == engine.count("closed")
    })
    .await;
    let log = engine.log();
    // The kept search is old now, and no page wants a new one.
    crate::later(61).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(engine.log(), log, "nothing is read after the last page");

    let mut again = list_channel(port).await;
    let load = next(&mut again, "containers.load", PATIENCE).await;
    assert!(load.is_some(), "a new page starts the reads again");
}

#[tokio::test]
async fn two_pages_share_one_reader() {
    let engine = Fake::new("docker", "1.44");
    let times = WatchTimes {
        load: Duration::from_millis(500),
        ..only_events()
    };
    let (_daemon, port) = serve([&engine], times).await;
    let mut first = watched(&engine, port).await;
    let mut second = list_channel(port).await;

    let mut frames = Vec::new();
    for channel in [&mut first, &mut second] {
        let mut heard = Vec::new();
        for _ in 0..4 {
            let load = next(channel, "containers.load", PATIENCE).await;
            heard.push(load.expect("a load frame per sample")["at_ms"].clone());
        }
        frames.push(heard);
    }
    let shared = frames[1].iter().filter(|at| frames[0].contains(*at));
    assert!(shared.count() > 0, "both hear the same samples: {frames:?}");

    engine.say(&[START]);
    for channel in [&mut first, &mut second] {
        let dirty = next(channel, "containers.dirty", PATIENCE).await;
        assert!(dirty.is_some(), "each page hears the event");
    }
    assert_eq!(engine.asked("/events"), 1, "one event stream");

    // The one that stays keeps the reads of both.
    first.close(None).await.expect("the first page closes");
    engine.say(&[DIE]);
    let dirty = next(&mut second, "containers.dirty", PATIENCE).await;
    assert!(dirty.is_some(), "the second page still hears");
    assert_eq!(engine.asked("/events"), 1);
}

#[tokio::test]
async fn a_reconnected_stream_marks_the_list_dirty() {
    let engine = Fake::new("docker", "1.44");
    let (_daemon, port) = serve([&engine], only_events()).await;
    let mut channel = watched(&engine, port).await;

    engine.say(&["end"]);
    // The loss and the opening are one frame or two, by the time between them.
    while next(&mut channel, "containers.dirty", PATIENCE)
        .await
        .is_some()
    {
        if engine.count("streaming") == 2 {
            break;
        }
    }
    assert_eq!(engine.count("streaming"), 2, "the stream is opened again");
    while next(&mut channel, "containers.dirty", QUIET)
        .await
        .is_some()
    {}

    engine.say(&[START]);
    let dirty = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert!(dirty.is_some(), "the new stream is heard");
}

#[tokio::test]
async fn a_silent_engine_is_reconnected() {
    // The search asks the first, the opening the second and the check the third.
    let engine = Fake::new("docker", "1.44").with("--silent-at", "/_ping=3");
    let limits = Limits {
        call: Duration::from_secs(3),
        watch: WatchTimes {
            ping: Duration::from_millis(100),
            ..only_events()
        },
        ..Limits::default()
    };
    let (_daemon, port) = serve_within([&engine], &limits).await;
    let mut channel = watched(&engine, port).await;
    let dirty = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert!(dirty.is_some(), "the page reads why");
    wait_until("the stream is opened again", || {
        engine.count("streaming") == 2
    })
    .await;
}

#[tokio::test]
async fn a_limited_engine_is_read_again_and_never_sampled() {
    let limited = Fake::new("podman-limited", "1.40");
    let docker = Fake::new("docker", "1.44");
    let times = WatchTimes {
        load: Duration::from_millis(300),
        limited: Duration::from_millis(400),
        ..only_events()
    };
    let (_daemon, port) = serve([&limited, &docker], times).await;
    let mut channel = list_channel(port).await;

    let mut frames = [0, 0];
    while frames[0] < 4 {
        let dirty = next(&mut channel, "containers.dirty", PATIENCE).await;
        let dirty = dirty.expect("a limited engine is read on a timer");
        let of = usize::from(dirty["engine"] == DOCKER);
        frames[of] += 1;
    }
    assert_eq!(frames[1], 1, "the other engine has only its opening frame");

    let load = next(&mut channel, "containers.load", PATIENCE).await;
    let load = load.expect("the other engine has a load");
    let ids: Vec<_> = load["engines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|engine| engine["id"].clone())
        .collect();
    assert_eq!(ids, [json!(DOCKER)]);
    assert!(docker.asked("/stats") > 1);
    assert_eq!(limited.asked("/stats"), 0);
}

#[tokio::test]
async fn an_open_with_an_unknown_level_is_refused() {
    let engine = Fake::new("docker", "1.44");
    let (_daemon, port) = serve([&engine], only_events()).await;
    let socket = page::connect(port).await;
    let mut channel = Channel::open(socket, "containers", json!({ "level": "other" })).await;
    let end = tokio::time::timeout(PATIENCE, channel.next()).await;
    assert!(end.is_ok(), "the channel ends");
    assert_eq!(channel.closed_reason(), Some("refused"));
}

#[tokio::test]
async fn a_view_that_is_turned_off_ends_the_watch() {
    let engine = Fake::new("docker", "1.44");
    let times = WatchTimes {
        load: Duration::from_millis(100),
        ..only_events()
    };
    let (daemon, port) = serve([&engine], times).await;
    let mut channel = watched(&engine, port).await;
    daemon.switch(false).await;
    wait_until("each tunnel is closed", || {
        engine.count("open") == engine.count("closed")
    })
    .await;
    let log = engine.log();
    tokio::time::sleep(QUIET).await;
    assert_eq!(engine.log(), log, "a view that is off reads nothing");

    while next(&mut channel, "containers.load", QUIET).await.is_some() {}
    daemon.switch(true).await;
    let load = next(&mut channel, "containers.load", PATIENCE).await;
    assert!(load.is_some(), "the same page is served again");
}
