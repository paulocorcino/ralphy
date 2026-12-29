use std::time::Duration;

use super::*;
use crate::router_tracking;

/// A daemon with no listener bound has nothing to serve: it does not wait
/// for the stop signal.
#[tokio::test]
async fn with_no_listener_the_serving_ends_at_once() {
    let (_stop_tx, stop) = tokio::sync::watch::channel(false);
    let served = tokio::time::timeout(
        Duration::from_secs(5),
        serve_listeners(
            None,
            #[cfg(unix)]
            None,
            axum::Router::new(),
            stop,
        ),
    )
    .await;
    assert!(
        matches!(served, Ok(Ok(()))),
        "serving with no listener returns Ok at once: {served:?}"
    );
}

/// A clean stop saves the screen of each console after the serving ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_clean_stop_saves_the_screen_of_each_console() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = std::sync::Arc::new(session::SessionManager::continuing(
        dir.path().join("daemon-session-id"),
    ));
    let spec = session::console_spec(std::env::temp_dir(), 24, 80, None);
    let (_id, mut att) = sessions
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "console".to_owned(),
            None,
            None,
            Some("rec-1".to_owned()),
            spec,
        )
        .expect("the platform shell must spawn");
    let marker = "screen-kept-at-stop";
    att.write(marker.as_bytes()).unwrap();
    let mut shown = Vec::new();
    let echoed = tokio::time::timeout(Duration::from_secs(20), async {
        while !String::from_utf8_lossy(&shown).contains(marker) {
            let piece = att.rx.recv().await.unwrap();
            // ConPTY asks where the cursor is and waits for the answer.
            if piece.windows(4).any(|w| w == b"\x1b[6n") {
                att.write(b"\x1b[1;1R").unwrap();
            }
            shown.extend_from_slice(&piece);
        }
    })
    .await;
    assert!(
        echoed.is_ok(),
        "the console shows the typed text: {shown:?}"
    );
    let (_stop_tx, stop) = tokio::sync::watch::channel(false);
    let (_sockets, drain) = mux::tracked();
    let served = serve_then_save(
        None,
        #[cfg(unix)]
        None,
        axum::Router::new(),
        (stop, drain, mux::tracked().1),
        (Some(std::sync::Arc::clone(&sessions)), Some(dir.path())),
    )
    .await;
    served.unwrap();
    let saved = sessions.saved_screen_text("rec-1").unwrap_or_default();
    assert!(saved.contains(marker), "the saved screen: {saved:?}");
}

/// Serves `app` until a stop that comes at once, and says how long that took.
async fn time_of_a_stop(app: axum::Router, listener: tokio::net::TcpListener) -> Duration {
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (operations, left) = mux::tracked();
    let running = operations.hold();
    let ends = async {
        // The request below is asked by now.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let began = Instant::now();
        stop.send_replace(true);
        tokio::time::sleep(Duration::from_secs(4)).await;
        drop(running);
        began
    };
    let served = serve_then_save(
        Some(listener),
        #[cfg(unix)]
        None,
        app,
        (stopped, mux::tracked().1, left),
        (None, None),
    );
    let (served, began) = tokio::join!(async { (served.await, Instant::now()) }, ends);
    served.0.unwrap();
    served.1.duration_since(began)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stop_waits_for_an_operation_and_not_for_ever_for_a_request() {
    let bind = || tokio::net::TcpListener::bind("127.0.0.1:0");
    let took = time_of_a_stop(axum::Router::new(), bind().await.unwrap()).await;
    assert!(took >= Duration::from_secs(4), "it waits: {took:?}");

    let never = axum::routing::get(std::future::pending::<()>);
    let app = axum::Router::new().route("/never", never);
    let listener = bind().await.unwrap();
    let mut page = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let request = b"GET /never HTTP/1.1\r\nHost: x\r\n\r\n";
    tokio::io::AsyncWriteExt::write_all(&mut page, request)
        .await
        .unwrap();
    let served = time_of_a_stop(app, listener);
    let took = tokio::time::timeout(Duration::from_secs(20), served).await;
    let took = took.expect("the stop ends");
    // `ralphy daemon stop` ends the process after 10 s.
    assert!(took < Duration::from_secs(9), "{took:?}");
}

/// The stop of the real process: the listeners stop, and `run` drops the
/// runtime right after, which would cut the last frames of a page socket
/// (#834). The stop waits for the open page socket, so a console's
/// `session-end {reason: daemon-shutdown}` can leave. The daemon runs on a
/// runtime of its own, dropped as `run` drops it.
#[tokio::test(flavor = "multi_thread")]
async fn the_process_stop_waits_for_an_open_page_socket() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    use crate::protocol::{self, Command, Frame};

    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/workbench", &dir.path().to_string_lossy());
    registry::save_to(&store, &registry_path).unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop_tx, stop) = tokio::sync::watch::channel(false);
    let daemon = spawn_daemon(registry_path, listener, stop);

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    let open = Frame::Command(Command {
        id: 0,
        verb: "channel.open".to_owned(),
        payload: serde_json::json!({
            "channel": 1, "kind": "console", "repo": "owner/workbench", "console": 1,
        }),
    });
    ws.send(Message::Binary(protocol::encode(&open).into()))
        .await
        .unwrap();

    // The verbs of the inner frames on channel 1, until `session-end`.
    let mut verbs = Vec::new();
    let mut inner = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(Ok(message)) = ws.next().await {
            let Message::Binary(bytes) = message else {
                continue;
            };
            let Ok(Frame::Channel {
                channel: 1,
                more,
                piece,
            }) = protocol::decode(&bytes)
            else {
                continue;
            };
            inner.extend_from_slice(&piece);
            if more {
                continue;
            }
            if let Ok(Frame::Command(c)) = protocol::decode(&std::mem::take(&mut inner)) {
                if c.verb == "session-open" {
                    stop_tx.send(true).unwrap();
                }
                let reason = c.payload["reason"].as_str().map(str::to_owned);
                verbs.push((c.verb, reason));
                if verbs.last().is_some_and(|(verb, _)| verb == "session-end") {
                    break;
                }
            }
        }
    })
    .await;
    assert!(read.is_ok(), "the console ends after the stop: {verbs:?}");
    assert_eq!(
        verbs.last(),
        Some(&("session-end".to_owned(), Some("daemon-shutdown".to_owned()))),
        "the console tells the page the daemon stopped"
    );
    // The page has not closed its socket: the process waits for it, up to
    // the bound, instead of dropping the runtime under it.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !daemon.is_finished(),
        "the daemon's stop waits for an open page socket"
    );
    drop(ws);
    let joined = tokio::task::spawn_blocking(move || daemon.join());
    let served = tokio::time::timeout(SOCKETS_WAIT, joined)
        .await
        .expect("the daemon stops within the bound")
        .unwrap();
    served.unwrap().unwrap();
}

/// The daemon on a thread and a runtime of its own, serving `listener` until
/// `stop`; the thread ends when `run` would drop the runtime.
fn spawn_daemon(
    registry_path: PathBuf,
    listener: std::net::TcpListener,
    stop: tokio::sync::watch::Receiver<bool>,
) -> std::thread::JoinHandle<Result<()>> {
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let served = runtime.block_on(async move {
            let (sockets, drain) = mux::tracked();
            let app = router_tracking(
                crate::routes::store_identity(None, &registry_path),
                registry_path,
                PathBuf::from("does-not-exist"),
                StorePaths::default(),
                Instant::now(),
                stop.clone(),
                auth::AuthState::localhost(),
                sockets,
            );
            let tcp = tokio::net::TcpListener::from_std(listener).unwrap();
            serve_until_stopped(
                Some(tcp),
                #[cfg(unix)]
                None,
                app,
                (stop, drain),
                std::future::ready(()),
            )
            .await
        });
        drop(runtime);
        served
    })
}

/// The tray reads the arguments of the next start from the pid file.
#[test]
fn a_shutdown_keeps_the_pid_file_and_the_next_start_removes_the_mark() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let store = dir.path();
    let args = ["daemon".to_owned()];
    let record = || {
        pidfile::write_in(store, std::process::id(), Path::new("ralphy"), &args).expect("written");
        drop(PidfileGuard(store.to_path_buf()));
        pidfile::read_args_in(store)
    };
    shutdown_mark::set_in(store).expect("the mark");
    assert_eq!(record(), args);
    drop(own_store(store).expect("the store is free"));
    assert!(!shutdown_mark::is_set_in(store));
    assert!(record().is_empty(), "a clean stop forgets the daemon");
}
