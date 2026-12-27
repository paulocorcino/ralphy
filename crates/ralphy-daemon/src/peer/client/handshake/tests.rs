use super::*;

#[test]
fn a_403_is_a_legible_rejection() {
    assert_eq!(
        http_verdict(403, false, false),
        Some(PeerStatus::Unauthorized {
            tunnel: false,
            reading: false
        })
    );
    assert_eq!(
        http_verdict(403, true, false),
        Some(PeerStatus::Unauthorized {
            tunnel: true,
            reading: false
        })
    );
}

#[test]
fn only_a_401_of_a_tunnel_asks_for_the_new_token() {
    let mut peer = PeerDescriptor {
        daemon_id: "x".to_owned(),
        name: "forge".to_owned(),
        avatar: String::new(),
        address: "127.0.0.1".to_owned(),
        port: 7402,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        token: "old".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        nudge: None,
        tunnel: None,
    };
    assert!(!token_is_refused(401, &peer), "a WSL peer writes its own");
    peer.tunnel = Some(crate::peer::TunnelSpec {
        destination: "forge".to_owned(),
        peer_port: 7257,
        peer_socket: None,
        local_port: 7402,
        identity_file: None,
        uses_peer_key: true,
        local_name: None,
    });
    assert!(token_is_refused(401, &peer));
    for other in [200, 403, 500, 502] {
        assert!(!token_is_refused(other, &peer), "{other}");
    }
}

#[test]
fn a_status_that_is_not_200_or_a_refusal_is_unreachable() {
    assert_eq!(
        http_verdict(500, false, false),
        Some(PeerStatus::Unreachable {
            why: "peer answered HTTP 500 to the handshake".to_owned()
        })
    );
    assert_eq!(http_verdict(200, false, false), None);
}

#[test]
fn a_protocol_version_that_does_not_fit_in_u32_is_not_reachable() {
    let ours = u64::from(PEER_PROTOCOL_VERSION);
    let exact = serde_json::json!({"protocol_version": ours});
    assert_eq!(protocol_verdict(Some(&exact)), PeerStatus::Reachable);
    let wrapped = serde_json::json!({"protocol_version": (1u64 << 32) + ours});
    assert_eq!(
        protocol_verdict(Some(&wrapped)),
        PeerStatus::Unreachable {
            why: "the handshake answered without a protocol_version".to_owned()
        }
    );
}

#[test]
fn a_hello_without_a_protocol_version_is_not_reachable() {
    let hello = serde_json::json!({"daemon_id": "x"});
    assert_eq!(
        protocol_verdict(Some(&hello)),
        PeerStatus::Unreachable {
            why: "the handshake answered without a protocol_version".to_owned()
        }
    );
    assert_eq!(
        protocol_verdict(None),
        PeerStatus::Unreachable {
            why: "the handshake answered without a protocol_version".to_owned()
        }
    );
}

/// A server that answers each request with a 200 hello of the daemon `id`.
async fn hello_of(id: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body = serde_json::json!({
        "daemon_id": id,
        "environment": "Linux",
        "protocol_version": PEER_PROTOCOL_VERSION,
    })
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0u8; 2048];
            if socket.read(&mut request).await.is_err() {
                continue;
            }
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n";
            let answer = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
            if let Err(e) = socket.write_all(answer.as_bytes()).await {
                tracing::debug!(error = %e, "the stand-in peer could not answer");
            }
        }
    });
    port
}

#[tokio::test]
async fn a_tunnel_peer_that_answers_ends_the_wait_of_its_readings() {
    let store = tempfile::tempdir().unwrap();
    let port = hello_of("x").await;
    let peer = PeerDescriptor {
        daemon_id: "x".to_owned(),
        name: "forge".to_owned(),
        avatar: String::new(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        token: "tok".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        nudge: None,
        tunnel: Some(crate::peer::TunnelSpec {
            destination: "forge".to_owned(),
            peer_port: 7257,
            peer_socket: None,
            local_port: port,
            identity_file: None,
            uses_peer_key: true,
            local_name: None,
        }),
    };
    renew::ended_for_test(store.path().to_owned(), "x");
    assert!(!renew::reads_on_for_test("x"));
    let me = SelfRef {
        port: 1,
        daemon_id: "me",
    };
    let status = handshake(&peer, me, &mut None).await;
    assert_eq!(status, PeerStatus::Reachable);
    assert!(
        renew::reads_on_for_test("x"),
        "an accepted token starts them again"
    );
}

/// The diagnosis of a tunnel peer starts `ssh`, and its status is then about the tunnel.
#[tokio::test]
async fn an_undiagnosed_probe_does_not_ask_about_the_tunnel() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let peer = PeerDescriptor {
        daemon_id: "undiagnosed".to_owned(),
        name: "forge".to_owned(),
        avatar: String::new(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        token: "tok".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        nudge: None,
        tunnel: Some(crate::peer::TunnelSpec {
            destination: "ralphy-check.invalid".to_owned(),
            peer_port: 7257,
            peer_socket: None,
            local_port: port,
            identity_file: None,
            uses_peer_key: false,
            local_name: None,
        }),
    };
    let me = SelfRef {
        port: 1,
        daemon_id: "me",
    };
    let status = probe_undiagnosed(&peer, me).await;
    assert_eq!(status.state(), "unreachable", "{status:?}");
}
