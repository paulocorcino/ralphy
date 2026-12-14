//! A fake of Google's OAuth endpoints and of Drive API v3, in memory on `127.0.0.1:0`.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::Endpoints;

mod drive;

use drive::Store;

pub(super) const ACCOUNT: &str = "op@example.com";
pub(super) const VERIFY_URL: &str = "https://www.google.com/device";

/// What the fake does with one request.
#[derive(Debug)]
pub(super) enum Answer {
    Json(u16, String),
    /// A reply with extra headers and a body of any bytes.
    Raw {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// Announces a body of this many bytes and writes it until the client stops reading.
    Endless(usize),
    /// Closes the connection without a reply.
    Drop,
}

/// One request the fake served.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) method: String,
    /// The path with its query.
    pub(super) path: String,
    pub(super) body: String,
}

/// One request as the fake reads it.
#[derive(Debug)]
struct Request {
    method: String,
    target: String,
    path: String,
    query: HashMap<String, String>,
    content_type: String,
    body: Vec<u8>,
}

#[derive(Debug, Default)]
struct Shared {
    base: String,
    stop: AtomicBool,
    codes: AtomicU32,
    seen: Mutex<Vec<Seen>>,
    token_answers: Mutex<VecDeque<Answer>>,
    store: Mutex<Store>,
    quota_full: AtomicBool,
    broken_list: AtomicBool,
    refuse_once: AtomicBool,
    endless_media: AtomicUsize,
    written: AtomicUsize,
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
        let shared = Arc::new(Shared {
            base: format!("http://127.0.0.1:{port}"),
            ..Shared::default()
        });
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

    /// From now on every upload answers 403 `storageQuotaExceeded`.
    pub(super) fn fill_quota(&self) {
        self.shared.quota_full.store(true, Ordering::SeqCst);
    }

    /// The next Drive call answers 401, as for an access token Google no longer takes.
    pub(super) fn refuse_next_drive_call(&self) {
        self.shared.refuse_once.store(true, Ordering::SeqCst);
    }

    /// From now on `files.list` answers `{}`.
    pub(super) fn break_list(&self) {
        self.shared.broken_list.store(true, Ordering::SeqCst);
    }

    /// From now on a download announces `len` bytes and writes them until the client stops.
    pub(super) fn serve_endless_media(&self, len: usize) {
        self.shared.endless_media.store(len, Ordering::SeqCst);
    }

    /// How many folders of this name the fake holds.
    pub(super) fn folders_named(&self, name: &str) -> usize {
        self.shared.store.lock().expect("lock").folders_named(name)
    }

    /// Stops the fake, and gives the bytes it wrote of endless downloads.
    pub(super) fn finish(mut self) -> usize {
        self.stop();
        self.shared.written.load(Ordering::SeqCst)
    }

    fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            assert!(handle.join().is_ok(), "the fake server panicked");
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop();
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
    let request = read_request(&mut reader);
    shared.seen.lock().expect("lock").push(Seen {
        method: request.method.clone(),
        path: request.target.clone(),
        body: String::from_utf8_lossy(&request.body).into_owned(),
    });
    let answer = route(&request, shared);
    let mut stream = reader.into_inner();
    let (status, headers, body) = match answer {
        Answer::Drop => return,
        Answer::Endless(len) => return endless(&mut stream, len, shared),
        Answer::Json(status, body) => (status, json_headers(), body.into_bytes()),
        Answer::Raw {
            status,
            headers,
            body,
        } => (status, headers, body),
    };
    write_answer(&mut stream, status, &headers, &body);
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Content-Type".to_owned(), "application/json".to_owned())]
}

fn write_answer(stream: &mut TcpStream, status: u16, headers: &[(String, String)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {status} X\r\n");
    for (name, value) in headers {
        write!(head, "{name}: {value}\r\n").expect("writing to a String");
    }
    write!(
        head,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .expect("writing to a String");
    // The client may have gone; the test reads what it got.
    if stream.write_all(head.as_bytes()).is_err() || stream.write_all(body).is_err() {
        return;
    }
    if let Err(e) = stream.flush() {
        eprintln!("the fake did not flush: {e}");
    }
}

fn endless(stream: &mut TcpStream, len: usize, shared: &Shared) {
    let head = format!("HTTP/1.1 200 X\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let chunk = vec![0u8; 64 * 1024];
    let mut left = len;
    while left > 0 {
        let size = left.min(chunk.len());
        if stream.write_all(&chunk[..size]).is_err() {
            return;
        }
        shared.written.fetch_add(size, Ordering::SeqCst);
        left -= size;
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Request {
    let mut line = String::new();
    reader.read_line(&mut line).expect("request line");
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or_default().to_owned();
    let target = words.next().unwrap_or_default().to_owned();
    let (mut length, mut content_type) = (0, String::new());
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("header");
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().expect("content length");
        } else if name.eq_ignore_ascii_case("content-type") {
            value.trim().clone_into(&mut content_type);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).expect("body");
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    Request {
        method,
        path: path.to_owned(),
        query: drive::parse_query(query),
        target: target.clone(),
        content_type,
        body,
    }
}

fn route(request: &Request, shared: &Shared) -> Answer {
    let ok = |body: String| Answer::Json(200, body);
    match request.path.as_str() {
        "/device/code" => {
            let n = shared.codes.fetch_add(1, Ordering::SeqCst) + 1;
            ok(format!(
                r#"{{"device_code":"dev-{n}","user_code":"CODE-{n}",
                "verification_url":"{VERIFY_URL}","expires_in":1800,"interval":0}}"#
            ))
        }
        "/token" => token(request, shared),
        "/revoke" => ok("{}".to_owned()),
        "/drive/v3/about" => ok(format!(r#"{{"user":{{"emailAddress":"{ACCOUNT}"}}}}"#)),
        _ => drive::route(request, shared),
    }
}

/// A queued answer; else a refresh is granted and a device code is pending.
fn token(request: &Request, shared: &Shared) -> Answer {
    let queued = shared.token_answers.lock().expect("lock").pop_front();
    let refresh = String::from_utf8_lossy(&request.body).contains("grant_type=refresh_token");
    match queued {
        Some(answer) => answer,
        None if refresh => Answer::Json(200, r#"{"access_token":"access-r"}"#.to_owned()),
        None => Answer::Json(428, r#"{"error":"authorization_pending"}"#.to_owned()),
    }
}
