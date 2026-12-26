//! The real binary has a TLS provider: an HTTPS call that fails is an error, never a panic.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

/// Answers one connection of `listener` with `reply`, and sends the first byte it read.
fn answer_once(listener: TcpListener, reply: String) -> Receiver<u8> {
    let (sender, first_byte) = channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        stream.set_read_timeout(Some(WAIT)).expect("a read limit");
        let mut first = [0; 1];
        stream.read_exact(&mut first).expect("the request reads");
        sender.send(first[0]).expect("the test waits for it");
        stream.write_all(reply.as_bytes()).expect("the reply");
        stream.shutdown(Shutdown::Write).expect("the reply ends");
        // A close with unread bytes resets the connection, and the caller loses the reply.
        std::io::copy(&mut stream, &mut std::io::sink()).expect("the rest of the request");
    });
    first_byte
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
    let asked = answer_once(http, redirect);
    let handshake = answer_once(https, "not TLS\r\n".to_owned());

    let out = crate::support::ralphy_command()
        .args(["vault", "list"])
        .current_dir(store.path())
        .env("RALPHY_DAEMON_DIR", store.path())
        .output()
        .expect("spawning ralphy");

    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(asked.recv_timeout(WAIT), Ok(b'P'), "a POST arrives: {said}");
    // 0x16 opens a TLS handshake record.
    assert_eq!(handshake.recv_timeout(WAIT), Ok(0x16), "{said}");
}
