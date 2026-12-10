use std::time::Duration;

use axum::routing::get;

use super::*;

/// A stand-in neighbor named `name`, served on a fresh loopback port.
async fn serve_neighbor(name: &'static str) -> (u16, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = axum::Router::new().route(
        "/api/neighbor",
        get(move || async move {
            axum::Json(Neighbor {
                name: name.to_owned(),
                avatar: "🦊".to_owned(),
                port,
            })
        }),
    );
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (port, task)
}

/// A port that accepts each connection and never answers.
async fn serve_silent() -> (u16, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    (port, task)
}

fn names(list: &[Neighbor]) -> Vec<&str> {
    list.iter().map(|n| n.name.as_str()).collect()
}

#[tokio::test]
async fn a_silent_port_does_not_slow_the_list() {
    let (silent, _silent_task) = serve_silent().await;
    let (b, _b_task) = serve_neighbor("b").await;
    let search = NeighborSearch::new(vec![silent, b]);
    let started = std::time::Instant::now();
    let list = search.list().await;
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the list took {:?}",
        started.elapsed()
    );
    assert_eq!(names(&list), ["b"]);
    assert_eq!(list[0].port, b);
}

#[tokio::test]
async fn the_list_is_kept_for_30_seconds() {
    let (b, b_task) = serve_neighbor("b").await;
    let search = NeighborSearch::new(vec![b]);
    assert_eq!(names(&search.list().await), ["b"]);

    b_task.abort();
    assert!(b_task.await.unwrap_err().is_cancelled());
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(29)).await;
    assert_eq!(names(&search.list().await), ["b"], "kept within 30 s");

    tokio::time::advance(Duration::from_secs(2)).await;
    assert!(search.list().await.is_empty(), "asked again after 30 s");
}

/// A port that answers every neighbor request with `body`, counting the requests.
async fn serve_reply(
    body: String,
) -> (
    u16,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&hits);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = axum::Router::new().route(
        "/api/neighbor",
        get(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            let body = body.clone();
            async move { ([("content-type", "application/json")], body) }
        }),
    );
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (port, hits, task)
}

#[tokio::test]
async fn a_reply_with_an_extra_field_is_skipped() {
    let body = r#"{"name":"x","avatar":"a","port":1,"admin":true}"#.to_owned();
    let (odd, _, _odd_task) = serve_reply(body).await;
    let (b, _b_task) = serve_neighbor("b").await;
    let list = NeighborSearch::new(vec![odd, b]).list().await;
    assert_eq!(names(&list), ["b"]);
}

#[tokio::test]
async fn a_reply_with_a_too_long_name_is_skipped() {
    let name = "a".repeat(MAX_FIELD_CHARS + 1);
    let body = format!(r#"{{"name":"{name}","avatar":"a","port":1}}"#);
    let (long, _, _long_task) = serve_reply(body).await;
    let (b, _b_task) = serve_neighbor("b").await;
    let list = NeighborSearch::new(vec![long, b]).list().await;
    assert_eq!(names(&list), ["b"]);
}

#[tokio::test]
async fn callers_at_once_share_one_search() {
    let body = r#"{"name":"x","avatar":"a","port":1}"#;
    let (p1, hits1, _t1) = serve_reply(body.to_owned()).await;
    let (p2, hits2, _t2) = serve_reply(body.to_owned()).await;
    let search = NeighborSearch::new(vec![p1, p2]);
    let lists = futures_util::future::join_all((0..5).map(|_| search.list())).await;
    assert!(lists.iter().all(|l| names(l) == ["x", "x"]));
    let ordering = std::sync::atomic::Ordering::SeqCst;
    assert_eq!((hits1.load(ordering), hits2.load(ordering)), (1, 1));
}

#[test]
fn the_search_asks_every_port_of_the_range_but_its_own() {
    let own = *crate::PORT_RANGE.start() + 3;
    let asked = ports_to_ask(own);
    assert!(!asked.contains(&own));
    assert_eq!(asked.len(), crate::PORT_RANGE.count() - 1);
    assert!(crate::PORT_RANGE
        .filter(|p| *p != own)
        .all(|p| asked.contains(&p)));
}
