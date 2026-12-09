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
