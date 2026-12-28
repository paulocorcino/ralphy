//! What a page of the main daemon does with the containers of a peer: an operation, a
//! log and a shell. Each one runs on the peer.

mod shell_on_peer;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::routing::post;
use axum::Router;
use ralphy_daemon::peer::PEER_PROTOCOL_VERSION;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tower::ServiceExt as _;

use crate::detail::database;
use crate::live::{listen, next, wait_until, DOCKER, PATIENCE, QUIET};
use crate::logs::log_frame;
use crate::operations::{audit_lines, operations};
use crate::page::{self, Channel};
use crate::peers::{closed_port, descriptor, main_daemon, name_peer, peer, stand_in};
use crate::peers::{OTHER, PEER, TOKEN};
use crate::shell::{self, refused, with_bearer};
use crate::{later, Daemon, Fake, DAEMON_ID};

const STOP: &str = "engine.container.stop";
pub(crate) const DEVICE: &str = "0123456789abcdef0123456789abcdef";

pub(crate) fn on(daemon: &str) -> Value {
    json!({ "daemon": daemon, "engine": DOCKER, "id": database() })
}

/// The address of a peer whose link can drop.
struct Link {
    port: u16,
    cut: watch::Sender<bool>,
}

impl Link {
    async fn to(port: u16) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        let listener = listener.expect("bind a local port");
        let own = listener.local_addr().expect("read the address").port();
        let (cut, is_cut) = watch::channel(false);
        tokio::spawn(async move {
            let mut ended = is_cut.clone();
            loop {
                let mut near = tokio::select! {
                    near = listener.accept() => near.expect("a connection").0,
                    _ = ended.wait_for(|cut| *cut) => return,
                };
                let mut ended = is_cut.clone();
                tokio::spawn(async move {
                    let far = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
                    let mut far = far.expect("the peer listens");
                    // An end of one side is the end of the connection.
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
                        _ = ended.wait_for(|cut| *cut) => {}
                    }
                });
            }
        });
        Self { port: own, cut }
    }

    fn drop_it(&self) {
        self.cut.send(true).expect("the link listens");
    }
}

/// The device cookie that `daemon` gives a new browser, and the device in it.
pub(crate) async fn browser(daemon: &Daemon) -> (String, String) {
    let first = Request::get("/api/session").header(header::HOST, "127.0.0.1");
    let first = first.body(Body::empty()).expect("a request");
    let reply = daemon.router.clone().oneshot(first).await;
    let reply = reply.expect("the router answers");
    let cookie = reply.headers().get(header::SET_COOKIE);
    let cookie = cookie.and_then(|value| value.to_str().ok());
    let cookie = cookie.and_then(|value| value.split(';').next());
    let cookie = cookie.expect("a new browser gets a device").to_owned();
    let device = cookie.split('.').nth(1).expect("the cookie has the device");
    (cookie.clone(), device.to_owned())
}

/// Sends the stop `payload` to `path` with `headers`.
async fn stop(daemon: &Daemon, path: &str, payload: Value, headers: &[(&str, &str)]) -> Value {
    ask(daemon, path, (STOP, payload), headers).await
}

/// The reply of `path` to an Engine verb with `headers`.
pub(crate) async fn ask(
    daemon: &Daemon,
    path: &str,
    (verb, payload): (&str, Value),
    headers: &[(&str, &str)],
) -> Value {
    let command = json!({ "id": 1, "verb": verb, "payload": payload });
    let mut request = Request::post(path)
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let sent = daemon.send(request.body(Body::from(command.to_string())));
    let (status, reply) = sent.await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    reply
}

#[tokio::test]
async fn a_relayed_operation_is_audited_once_on_the_peer() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let (cookie, device) = browser(&main).await;
    main.containers().await;

    let reply = stop(&main, "/api/command", on(PEER), &[("cookie", &cookie)]).await;
    assert_eq!(reply, json!({ "status": "ok" }));
    assert_eq!((operations(&own), operations(&theirs)), (0, 1));
    assert_eq!(audit_lines(&main), [json!(null); 0], "no line here");
    let lines = audit_lines(&peer);
    let [line] = lines.as_slice() else {
        panic!("one line on the peer: {lines:?}");
    };
    let said = ["verb", "engine", "target", "device", "relayed_by"].map(|name| line[name].clone());
    let wanted = [STOP, DOCKER, "shop-db-1", &device, DAEMON_ID].map(|text| json!(text));
    assert_eq!(said, wanted, "{line}");

    stop(&main, "/api/command", on(DAEMON_ID), &[("cookie", &cookie)]).await;
    let lines = audit_lines(&main);
    assert_eq!(lines.len(), 1, "an own operation has its line here");
    assert_eq!(lines[0].get("relayed_by"), None);
}

#[tokio::test]
async fn only_a_machine_names_the_page_that_it_asks_for() {
    let engine = Fake::new("docker", "1.44");
    let (peer, _) = peer(&engine).await;
    let bearer = format!("Bearer {TOKEN}");
    let own = json!({ "engine": DOCKER, "id": database() });
    let of = |device, by| {
        [
            ("x-ralphy-relayed-device", device),
            ("x-ralphy-relayed-by", by),
        ]
    };
    let rows = [
        (of(DEVICE, DAEMON_ID), json!([DEVICE, DAEMON_ID])),
        (of("a\"b", "../x"), json!([null, "unknown"])),
    ];
    for (headers, wanted) in rows {
        let headers = [&headers[..], &[("authorization", &bearer)]].concat();
        stop(&peer, "/api/peer/command", own.clone(), &headers).await;
        let line = audit_lines(&peer).pop().expect("a line");
        assert_eq!(json!([line["device"], line["relayed_by"]]), wanted);
    }

    let daemon = main_daemon(&engine, &[]);
    let headers = of(DEVICE, DAEMON_ID);
    stop(&daemon, "/api/peer/command", own, &headers).await;
    let line = audit_lines(&daemon).pop().expect("a line");
    let named = (line.get("device"), line.get("relayed_by"));
    assert_eq!(named, (None, None), "a page can write any header");
}

#[tokio::test]
async fn a_peer_serves_an_engine_verb_and_routes_it_nowhere() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let command = post(move || {
        count.fetch_add(1, Ordering::SeqCst);
        async { axum::Json(json!({ "status": "ok" })) }
    });
    let other = stand_in(OTHER, Router::new().route("/api/peer/command", command)).await;
    let engine = Fake::new("docker", "1.44");
    let (peer, port) = peer(&engine).await;
    name_peer(&peer, &descriptor(OTHER, other));
    let bearer = format!("Bearer {TOKEN}");
    let relayed = [
        ("authorization", bearer.as_str()),
        ("x-ralphy-relayed-device", DEVICE),
        ("x-ralphy-relayed-by", DAEMON_ID),
    ];
    let own = json!({ "engine": DOCKER, "id": database() });
    let (served, page) = ("/api/peer/command", "/api/command");
    let rows = [
        (served, own.clone(), &relayed[..], None),
        (served, on(PEER), &relayed, None),
        (served, on(OTHER), &relayed, Some("containers-bad-target")),
        (served, own, &relayed[..1], Some("containers-operator-only")),
        (page, on(OTHER), &relayed, Some("containers-operator-only")),
    ];
    for (path, payload, headers, failure) in rows {
        let reply = stop(&peer, path, payload.clone(), headers).await;
        let code = reply.pointer("/failure/code").and_then(Value::as_str);
        assert_eq!(code, failure, "{path} {payload}: {reply}");
    }
    assert_eq!(operations(&engine), 2, "the two that are served");

    let mut open = shell::open(DOCKER, &database());
    open["daemon"] = json!(OTHER);
    let mut request = page::url(port).into_client_request().expect("a request");
    for (name, value) in relayed {
        let value = value.parse().expect("a header value");
        request.headers_mut().insert(name, value);
    }
    let socket = page::connect_request(request).await;
    let [code, _] = refused(Channel::open(socket, "console", open).await).await;
    assert_eq!(
        code, "containers-bad-target",
        "a shell is not relayed again"
    );
    let mut log = on(OTHER);
    log["level"] = json!("logs");
    let socket = with_bearer(port, TOKEN).await;
    let mut log = Channel::open(socket, "containers", log).await;
    assert_eq!(next(&mut log, "containers.log.end", PATIENCE).await, None);
    assert_eq!(log.closed_reason(), Some("refused"), "nor is a log");
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no other peer is asked");

    let main = main_daemon(&engine, &[(OTHER, other)]);
    stop(&main, page, on(OTHER), &[]).await;
    assert_eq!(asked.load(Ordering::SeqCst), 1, "a page's verb is relayed");
}

#[tokio::test]
async fn a_relay_that_times_out_is_sent_once() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let command = post(move || {
        count.fetch_add(1, Ordering::SeqCst);
        std::future::pending::<StatusCode>()
    });
    let silent = stand_in(PEER, Router::new().route("/api/peer/command", command)).await;
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, silent)]);
    let is_asked = || asked.load(Ordering::SeqCst) > 0;
    let (early, late) = (watch::Sender::new(false), watch::Sender::new(false));
    let relay = async {
        let reply = stop(&main, "/api/command", on(PEER), &[]).await;
        (reply, *early.borrow(), *late.borrow())
    };
    let clock = async {
        wait_until("the peer is asked", is_asked).await;
        later(53).await;
        tokio::time::sleep(QUIET).await;
        early.send_replace(true);
        later(2).await;
        tokio::time::sleep(QUIET).await;
        late.send_replace(true);
    };
    let ((reply, after_53, after_55), ()) = tokio::join!(relay, clock);
    assert_eq!((after_53, after_55), (true, false), "it waits 55 s");
    let code = &reply["failure"]["code"];
    assert_eq!(code, "containers-result-unknown", "{reply}");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "it is sent once");
    assert_eq!(
        audit_lines(&main),
        [json!(null); 0],
        "the peer has the line"
    );
}

#[tokio::test]
async fn an_operation_whose_link_drops_has_an_unknown_result() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let silent = format!("/containers/{}/stop=1", database());
    let theirs = theirs.with("--silent-at", &silent);
    let (_peer, port) = peer(&theirs).await;
    let link = Link::to(port).await;
    let main = main_daemon(&own, &[(PEER, link.port)]);
    let cut = async {
        wait_until("the engine is asked", || operations(&theirs) == 1).await;
        link.drop_it();
    };
    let (reply, ()) = tokio::join!(stop(&main, "/api/command", on(PEER), &[]), cut);
    let code = &reply["failure"]["code"];
    assert_eq!(code, "containers-result-unknown", "{reply}");
    tokio::time::sleep(QUIET).await;
    assert_eq!(operations(&theirs), 1, "it is sent once");
}

#[tokio::test]
async fn an_operation_that_is_not_sent_says_so() {
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, closed_port().await)]);
    let reply = stop(&main, "/api/command", on(PEER), &[]).await;
    assert_eq!(reply["failure"]["code"], "containers-not-sent", "{reply}");
    let said = reply["message"].as_str().expect("a person reads why");
    let start = "the request was not sent. Linux: peer did not answer";
    assert!(said.starts_with(start), "{said}");
    let lines = audit_lines(&main);
    let [line] = lines.as_slice() else {
        panic!("the peer has no line, so it is here: {lines:?}");
    };
    let named = (&line["target"], &line["peer"]);
    assert_eq!(named, (&json!(database()), &json!(PEER)), "{line}");
}

/// A peer that says who it is and is gone before the operation.
#[tokio::test]
async fn an_operation_with_no_connection_is_not_sent() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("bind a local port");
    let port = listener.local_addr().expect("read the address").port();
    let says = json!({ "daemon_id": PEER, "protocol_version": PEER_PROTOCOL_VERSION }).to_string();
    let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length:";
    let answer = format!("{head} {}\r\n\r\n{says}", says.len());
    let once = async move {
        let (mut socket, _) = listener.accept().await.expect("a connection");
        drop(listener);
        let mut request = [0; 2048];
        let read = socket.read(&mut request).await;
        assert!(read.expect("the hello is read") > 0);
        let sent = socket.write_all(answer.as_bytes()).await;
        sent.expect("the hello is answered");
    };
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, port)]);
    let (reply, ()) = tokio::join!(stop(&main, "/api/command", on(PEER), &[]), once);
    assert_eq!(reply["failure"]["code"], "containers-not-sent", "{reply}");
    let lines = audit_lines(&main);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["peer"], PEER, "{lines:?}");
}

/// The peer reads its own engine, so its fake sees the number that the page asked for.
#[tokio::test]
async fn a_log_of_a_peer_starts_with_the_lines_that_the_page_asks() {
    let own = Fake::new("docker", "1.44");
    let theirs = Fake::new("docker", "1.44").with_logs();
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let printed: Vec<String> = (1..=700).map(|n| format!("out line {n}\n")).collect();
    theirs.print(&printed.concat());
    let port = listen(&main).await;
    for (tail, first) in [(json!(600), "line 101"), (Value::Null, "line 201")] {
        let ask = json!({
            "level": "logs", "daemon": PEER, "engine": DOCKER, "id": database(), "tail": tail,
        });
        let mut page = Channel::open(page::connect(port).await, "containers", ask).await;
        let (_, lines) = log_frame(&mut page).await;
        assert_eq!(lines[0]["text"], first, "{tail}");
    }
}

async fn log_of_the_peer(port: u16) -> Channel {
    let ask = json!({ "level": "logs", "daemon": PEER, "engine": DOCKER, "id": database() });
    Channel::open(page::connect(port).await, "containers", ask).await
}

/// More than the sockets between the engine and the page hold.
#[tokio::test]
async fn a_log_follow_of_a_peer_loses_no_line() {
    const LINES: usize = 6_000;
    let own = Fake::new("docker", "1.44");
    let theirs = Fake::new("docker", "1.44").with_logs();
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    theirs.print("out hello\n");
    let mut page = log_of_the_peer(listen(&main).await).await;
    let (_, first) = log_frame(&mut page).await;
    assert_eq!(first, [json!({ "stream": "stdout", "text": "hello" })]);

    let numbered: Vec<String> = (0..LINES).map(|n| format!("{n} {:0>2000}", 0)).collect();
    let printed = numbered.iter().map(|line| format!("out {line}\n"));
    theirs.print(&printed.collect::<String>());
    // The page reads nothing for a while.
    tokio::time::sleep(QUIET).await;
    let mut got = Vec::new();
    while got.len() < LINES {
        let (_, lines) = log_frame(&mut page).await;
        let text = |line: &Value| line["text"].as_str().map(str::to_owned);
        got.extend(lines.iter().filter_map(text));
    }
    assert!(got == numbered, "each line, once and in order");

    theirs.print("end\n");
    let end = next(&mut page, "containers.log.end", PATIENCE).await;
    assert_eq!(end, Some(json!({ "reason": "ended" })), "the peer's reason");
    assert_eq!(own.log(), "", "the engine of the main daemon is not asked");
}

#[tokio::test]
async fn closing_the_page_ends_the_follow_on_the_peer() {
    for closes_all in [false, true] {
        let own = Fake::new("docker", "1.44");
        let theirs = Fake::new("docker", "1.44").with_logs();
        theirs.print("out hello\n");
        let (_peer, port) = peer(&theirs).await;
        let main = main_daemon(&own, &[(PEER, port)]);
        let mut page = log_of_the_peer(listen(&main).await).await;
        log_frame(&mut page).await;
        tokio::time::sleep(QUIET).await;
        assert!(theirs.count("open") > theirs.count("closed"), "it follows");
        if closes_all {
            drop(page);
        } else {
            page.close_channel().await.expect("the socket is open");
        }
        wait_until("each tunnel is closed", || {
            theirs.count("open") == theirs.count("closed")
        })
        .await;
    }
}

#[tokio::test]
async fn a_log_whose_peer_is_lost_says_so() {
    let own = Fake::new("docker", "1.44");
    let theirs = Fake::new("docker", "1.44").with_logs();
    theirs.print("out hello\n");
    let (_peer, port) = peer(&theirs).await;
    let link = Link::to(port).await;
    let main = main_daemon(&own, &[(PEER, link.port)]);
    let main_port = listen(&main).await;
    let mut page = log_of_the_peer(main_port).await;
    log_frame(&mut page).await;
    link.drop_it();
    let lost = Some(json!({ "reason": "engine-lost" }));
    let end = next(&mut page, "containers.log.end", PATIENCE).await;
    assert_eq!(end, lost, "the link dropped");
    let mut page = log_of_the_peer(main_port).await;
    let end = next(&mut page, "containers.log.end", PATIENCE).await;
    assert_eq!(end, lost, "the peer does not answer");
}
