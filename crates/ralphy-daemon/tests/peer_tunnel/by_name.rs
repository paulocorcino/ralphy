//! A host saved at a private address that no longer answers is dialled at
//! `<name>.local`, pinned to the key of the saved address.

use super::*;

const MOVED_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB7";

/// The fake `ssh` reaches the host only by its name.
fn only_the_name_answers(name: &str) {
    std::env::set_var(
        "RALPHY_TEST_EXIT_UNLESS_ARGV",
        format!("HostName={name}.local"),
    );
}

#[tokio::test]
async fn a_host_whose_address_changed_is_found_by_its_name_with_no_wait() {
    let _serial = SERIAL.lock().await;
    let fx = setup(60_000);
    only_the_name_answers("mac-mini");
    let tunnels = Tunnels::new();
    let spec = TunnelSpec {
        destination: "paulo@192.168.1.20".into(),
        local_name: Some("mac-mini".into()),
        ..spec(7405)
    };
    assert!(tunnels.ensure("mac", &spec).unwrap());
    wait_dead(&tunnels, "mac");
    assert!(
        tunnels.ensure("mac", &spec).unwrap(),
        "the name is tried at once"
    );
    let got = wait_lines(&fx.argv_log, 2);
    let base = "-N -L 127.0.0.1:7405:127.0.0.1:7257 -o BatchMode=yes \
                -o StrictHostKeyChecking=yes -o ConnectTimeout=15 \
                -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=3";
    assert_eq!(
        got,
        [
            format!("{base} -- paulo@192.168.1.20"),
            format!(
                "{base} -o HostName=mac-mini.local -o HostKeyAlias=192.168.1.20 \
                 -o StrictHostKeyChecking=yes -- paulo@192.168.1.20"
            ),
        ]
    );
    assert!(tunnels.is_alive("mac"), "the ssh by name holds the tunnel");
}

#[tokio::test]
async fn the_hosts_row_shows_the_name_in_use() {
    let _serial = SERIAL.lock().await;
    let _fx = setup(60_000);
    // A descriptor written before the machine name was stored: the peer's
    // name stands in for it.
    only_the_name_answers("svrapp");
    let peer_store = tempfile::tempdir().unwrap();
    let peer_app = app(
        MOVED_ID,
        peer_store.path(),
        AuthState::fixed(
            AuthPolicy::Bearer("peer-tok".to_owned()),
            SessionEpoch::in_memory_detached(),
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = tokio::spawn(async move {
        axum::serve(listener, peer_app).await.unwrap();
    });
    let mut moved = description("peer-tok");
    moved.daemon_id = Some(MOVED_ID.to_owned());
    let paired = peer::paired_descriptor(&moved, "paulo@10.0.0.7", port, None).unwrap();
    let store = tempfile::tempdir().unwrap();
    peer::write_descriptor(store.path(), &paired).unwrap();
    let spec = paired.tunnel_spec().unwrap();
    tunnels().ensure(MOVED_ID, &spec).unwrap();
    wait_dead(tunnels(), MOVED_ID);
    tunnels().ensure(MOVED_ID, &spec).unwrap();

    let local = app(LOCAL_ID, store.path(), AuthState::localhost());
    let (_, fleet) = call(&local, "GET", "/api/fleet").await;
    let row = peer_row(&fleet, MOVED_ID);
    assert_eq!(row["state"], "reachable", "got: {row}");
    assert_eq!(row["destination"], "paulo@10.0.0.7");
    assert_eq!(row["address_in_use"], "svrapp.local", "got: {row}");
    serving.abort();
}
