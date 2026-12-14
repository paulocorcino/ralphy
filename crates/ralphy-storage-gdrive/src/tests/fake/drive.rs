//! Drive's `files` endpoints of the fake, over a list of items in memory.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use serde_json::{json, Value};

use super::{Answer, Request, Shared};

const FOLDER: &str = "application/vnd.google-apps.folder";
const QUOTA: &str = r#"{"error":{"code":403,"errors":[{"reason":"storageQuotaExceeded"}]}}"#;

#[derive(Debug)]
struct Item {
    id: String,
    name: String,
    parent: String,
    folder: bool,
    bytes: Vec<u8>,
    properties: Value,
    created: String,
}

impl Item {
    fn json(&self) -> Value {
        let mime = if self.folder {
            FOLDER
        } else {
            "application/octet-stream"
        };
        json!({
            "id": self.id, "name": self.name, "mimeType": mime,
            "size": self.bytes.len().to_string(), "createdTime": self.created,
            "appProperties": self.properties,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct Store {
    items: Vec<Item>,
    next: u32,
    sessions: HashMap<String, Value>,
}

impl Store {
    pub(super) fn folders_named(&self, name: &str) -> usize {
        self.items
            .iter()
            .filter(|i| i.folder && i.name == name)
            .count()
    }

    fn next_id(&mut self) -> String {
        self.next += 1;
        format!("f{:06}", self.next)
    }

    fn add(&mut self, metadata: &Value, bytes: Vec<u8>) -> Answer {
        let text = |field: &str| metadata[field].as_str().unwrap_or_default().to_owned();
        let item = Item {
            id: self.next_id(),
            name: text("name"),
            parent: metadata["parents"][0]
                .as_str()
                .expect("a parent")
                .to_owned(),
            folder: metadata["mimeType"] == FOLDER,
            bytes,
            properties: metadata.get("appProperties").cloned().unwrap_or(json!({})),
            created: jiff::Timestamp::now().to_string(),
        };
        let answer = Answer::Json(200, item.json().to_string());
        self.items.push(item);
        answer
    }
}

pub(super) fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => {
                out.push(
                    std::str::from_utf8(&bytes[i + 1..i + 3])
                        .ok()
                        .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                        .expect("hex"),
                );
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).expect("utf-8")
}

pub(super) fn route(request: &Request, shared: &Shared) -> Answer {
    if shared.refuse_once.swap(false, Ordering::SeqCst) {
        return Answer::Json(401, r#"{"error":{"code":401}}"#.to_owned());
    }
    let mut store = shared.store.lock().expect("lock");
    let file_id = request.path.strip_prefix("/drive/v3/files/");
    match (request.method.as_str(), request.path.as_str(), file_id) {
        ("GET", "/drive/v3/files", _) => list(request, &store, shared),
        ("POST", "/drive/v3/files", _) => store.add(&json_of(&request.body), Vec::new()),
        ("POST", "/upload/drive/v3/files", _) => upload(request, &mut store, shared),
        ("PUT", "/upload/drive/v3/files", _) => {
            let metadata = store
                .sessions
                .remove(&request.query["upload_id"])
                .expect("an upload session");
            store.add(&metadata, request.body.clone())
        }
        ("GET", _, Some(id)) => media(id, &store, shared),
        ("DELETE", _, Some(id)) => {
            store.items.retain(|i| i.id != id);
            Answer::Raw {
                status: 204,
                headers: Vec::new(),
                body: Vec::new(),
            }
        }
        _ => Answer::Json(404, format!(r#"{{"error":"no route {}"}}"#, request.path)),
    }
}

fn json_of(body: &[u8]) -> Value {
    serde_json::from_slice(body).expect("a JSON body")
}

fn list(request: &Request, store: &Store, shared: &Shared) -> Answer {
    if shared.broken_list.load(Ordering::SeqCst) {
        return Answer::Json(200, "{}".to_owned());
    }
    let (mut parent, mut name, mut folder) = (String::new(), None, None);
    for clause in request.query["q"].split(" and ") {
        if let Some(p) = clause.strip_suffix(" in parents") {
            parent = unquote(p);
        } else if let Some(n) = clause.strip_prefix("name = ") {
            name = Some(unquote(n));
        } else if clause.starts_with("mimeType = ") {
            folder = Some(true);
        } else if clause.starts_with("mimeType != ") {
            folder = Some(false);
        }
    }
    let files: Vec<Value> = store
        .items
        .iter()
        .filter(|i| i.parent == parent)
        .filter(|i| name.as_ref().is_none_or(|n| *n == i.name))
        .filter(|i| folder.is_none_or(|f| f == i.folder))
        .map(Item::json)
        .collect();
    Answer::Json(200, json!({ "files": files }).to_string())
}

fn unquote(text: &str) -> String {
    text.trim_matches('\'')
        .replace("\\\'", "'")
        .replace("\\\\", "\\")
}

fn upload(request: &Request, store: &mut Store, shared: &Shared) -> Answer {
    if shared.quota_full.load(Ordering::SeqCst) {
        return Answer::Json(403, QUOTA.to_owned());
    }
    match request.query.get("uploadType").map(String::as_str) {
        Some("multipart") => {
            let (metadata, bytes) = multipart(request);
            store.add(&metadata, bytes)
        }
        Some("resumable") => {
            let id = store.next_id();
            store.sessions.insert(id.clone(), json_of(&request.body));
            let location = format!(
                "{}/upload/drive/v3/files?uploadType=resumable&upload_id={id}",
                shared.base
            );
            let headers = vec![("Location".to_owned(), location)];
            Answer::Raw {
                status: 200,
                headers,
                body: Vec::new(),
            }
        }
        other => panic!("an upload of type {other:?}"),
    }
}

fn multipart(request: &Request) -> (Value, Vec<u8>) {
    let boundary = request
        .content_type
        .split("boundary=")
        .nth(1)
        .expect("a boundary");
    let parts = split(&request.body, format!("--{boundary}").as_bytes());
    let payload = |part: &[u8]| {
        let start = find(part, b"\r\n\r\n").expect("a part head") + 4;
        part[start..part.len() - 2].to_vec()
    };
    (json_of(&payload(parts[1])), payload(parts[2]))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn split<'a>(mut hay: &'a [u8], separator: &[u8]) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    while let Some(at) = find(hay, separator) {
        parts.push(&hay[..at]);
        hay = &hay[at + separator.len()..];
    }
    parts.push(hay);
    parts
}

fn media(id: &str, store: &Store, shared: &Shared) -> Answer {
    let endless = shared.endless_media.load(Ordering::SeqCst);
    if endless > 0 {
        return Answer::Endless(endless);
    }
    match store.items.iter().find(|i| i.id == id) {
        Some(item) => Answer::Raw {
            status: 200,
            headers: Vec::new(),
            body: item.bytes.clone(),
        },
        None => Answer::Json(404, r#"{"error":{"code":404,"errors":[]}}"#.to_owned()),
    }
}
