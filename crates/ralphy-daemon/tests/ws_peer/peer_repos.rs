//! A peer's repository list may take longer than an ordinary peer request: the
//! peer runs `git` in every project before it answers.

use std::time::Duration;

use ralphy_daemon::peer::{client, PeerDescriptor, PEER_PROTOCOL_VERSION};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn descriptor(port: u16) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: "01TESTPEERREPOSTESTPEERR".to_owned(),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "WSL: Ubuntu".to_owned(),
        os: String::new(),
        token: "peer-tok".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    }
}

/// A peer that answers every request after `delay`, with an empty list.
async fn slow_peer(delay: Duration) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a local port");
    let port = listener
        .local_addr()
        .expect("read the bound address")
        .port();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0_u8; 8192];
                if matches!(sock.read(&mut buf).await, Ok(0) | Err(_)) {
                    return;
                }
                tokio::time::sleep(delay).await;
                let reply = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                             content-length: 2\r\nconnection: close\r\n\r\n[]";
                sock.write_all(reply.as_bytes())
                    .await
                    .expect("the client waits for the reply");
            });
        }
    });
    port
}

#[tokio::test]
async fn a_slow_repository_list_still_arrives() {
    let slow = client::PEER_TIMEOUT + Duration::from_millis(800);
    let peer = descriptor(slow_peer(slow).await);
    let (status, body) = client::get_repos(&peer)
        .await
        .expect("a list slower than an ordinary peer request must still be read");
    assert_eq!((status, body.as_slice()), (200, b"[]".as_slice()));
}
