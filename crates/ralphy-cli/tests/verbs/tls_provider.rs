//! The real binary has a TLS provider: an HTTPS call that fails is an error, never a panic.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

/// Answers one connection of `listener` with `reply`, then closes it.
fn answer_once(listener: TcpListener, reply: String) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        let read = stream.read(&mut [0; 4096]).expect("the request reads");
        assert!(read > 0, "the caller sent nothing");
        stream.write_all(reply.as_bytes()).expect("the reply");
    })
}

/// The port of the store answers with a redirect to HTTPS, so the binary starts a TLS
/// handshake with no call outside this computer.
#[test]
fn an_https_call_of_the_binary_starts_a_handshake() {
    let http = TcpListener::bind("127.0.0.1:0").expect("a port");
    let https = TcpListener::bind("127.0.0.1:0").expect("a port");
    let store = tempfile::tempdir().expect("a scratch store");
    let port = http.local_addr().expect("the address").port();
    std::fs::write(store.path().join("daemon.toml"), format!("port = {port}\n")).expect("a port");
    let target = https.local_addr().expect("the address");
    let redirect = format!(
        "HTTP/1.1 302 Found\r\nLocation: https://{target}/\r\nContent-Length: 0\r\n\
         Connection: close\r\n\r\n"
    );
    let first = answer_once(http, redirect);
    let second = answer_once(https, "not TLS\r\n".to_owned());

    let out = crate::support::ralphy_command()
        .args(["vault", "list"])
        .current_dir(store.path())
        .env("RALPHY_DAEMON_DIR", store.path())
        .output()
        .expect("spawning ralphy");

    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(!said.contains("panicked"), "{said}");
    first.join().expect("the redirect is sent");
    second.join().expect("a TLS handshake starts");
}
