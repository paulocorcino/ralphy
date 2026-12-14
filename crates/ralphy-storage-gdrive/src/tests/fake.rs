//! A fake of Google's OAuth endpoints and of Drive's `about`, on `127.0.0.1:0`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::Endpoints;

pub(super) const ACCOUNT: &str = "op@example.com";
pub(super) const VERIFY_URL: &str = "https://www.google.com/device";

/// What the fake does with one request to `/token`.
#[derive(Debug)]
pub(super) enum Answer {
    Json(u16, String),
    /// Closes the connection without a reply.
    Drop,
}

/// One request the fake served.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) path: String,
    pub(super) body: String,
}

#[derive(Debug, Default)]
struct Shared {
    stop: AtomicBool,
    codes: AtomicU32,
    seen: Mutex<Vec<Seen>>,
    token_answers: Mutex<VecDeque<Answer>>,
}

#[derive(Debug)]
pub(super) struct Fake {
    port: u16,
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl Fake {
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind the fake");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("addr").port();
        let shared = Arc::new(Shared::default());
        let served = Arc::clone(&shared);
        let handle = thread::spawn(move || serve(&listener, &served));
        Self {
            port,
            shared,
            handle: Some(handle),
        }
    }

    pub(super) fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub(super) fn endpoints(&self) -> Endpoints {
        Endpoints::new(&self.base(), &self.base()).expect("a loopback base is accepted")
    }

    /// Queues the answer of the next `/token` request; with none queued it is pending.
    pub(super) fn answer_token(&self, answer: Answer) {
        self.shared
            .token_answers
            .lock()
            .expect("lock")
            .push_back(answer);
    }

    pub(super) fn seen(&self) -> Vec<Seen> {
        self.shared.seen.lock().expect("lock").clone()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            assert!(handle.join().is_ok(), "the fake server panicked");
        }
    }
}

fn serve(listener: &TcpListener, shared: &Shared) {
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => handle(stream, shared),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("the fake could not accept: {e}"),
        }
    }
}

fn handle(stream: TcpStream, shared: &Shared) {
    stream.set_nonblocking(false).expect("blocking");
    let mut reader = BufReader::new(stream);
    let (path, body) = read_request(&mut reader);
    shared.seen.lock().expect("lock").push(Seen {
        path: path.clone(),
        body,
    });
    let answer = route(&path, shared);
    let mut stream = reader.into_inner();
    if let Answer::Json(status, body) = answer {
        let head = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        // The client may have gone; the test reads what it got.
        if stream
            .write_all(format!("{head}{body}").as_bytes())
            .is_err()
        {
            return;
        }
        if let Err(e) = stream.flush() {
            eprintln!("the fake did not flush: {e}");
        }
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> (String, String) {
    let mut line = String::new();
    reader.read_line(&mut line).expect("request line");
    let path = line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("header");
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().expect("content length");
            }
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).expect("body");
    (path, String::from_utf8_lossy(&body).into_owned())
}

fn route(path: &str, shared: &Shared) -> Answer {
    let ok = |body: String| Answer::Json(200, body);
    match path.split('?').next().unwrap_or_default() {
        "/device/code" => {
            let n = shared.codes.fetch_add(1, Ordering::SeqCst) + 1;
            ok(format!(
                r#"{{"device_code":"dev-{n}","user_code":"CODE-{n}",
                "verification_url":"{VERIFY_URL}","expires_in":1800,"interval":0}}"#
            ))
        }
        "/token" => shared
            .token_answers
            .lock()
            .expect("lock")
            .pop_front()
            .unwrap_or_else(|| {
                Answer::Json(428, r#"{"error":"authorization_pending"}"#.to_owned())
            }),
        "/revoke" => ok("{}".to_owned()),
        "/drive/v3/about" => ok(format!(r#"{{"user":{{"emailAddress":"{ACCOUNT}"}}}}"#)),
        other => Answer::Json(404, format!(r#"{{"error":"no route {other}"}}"#)),
    }
}
