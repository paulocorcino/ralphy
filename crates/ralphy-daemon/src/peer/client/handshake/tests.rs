use super::*;

#[test]
fn a_403_is_a_legible_rejection() {
    assert_eq!(
        http_verdict(403, false),
        Some(PeerStatus::Unauthorized { tunnel: false })
    );
    assert_eq!(
        http_verdict(403, true),
        Some(PeerStatus::Unauthorized { tunnel: true })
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
        http_verdict(500, false),
        Some(PeerStatus::Unreachable {
            why: "peer answered HTTP 500 to the handshake".to_owned()
        })
    );
    assert_eq!(http_verdict(200, false), None);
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
