//! The file verbs on Drive API v3. An object `<key>` of a cloud space is the file
//! `Ralphy/<space>/<key>`, one folder per segment of the key (ADR-0103 D4). Drive allows
//! two folders of one name, so a read looks in every one and a write uses the oldest.

mod query;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use ralphy_cloud_storage::{Key, Meta, Object, Space, StorageError};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::http::{self, Reply};
use query::Kind;

const ROOT_FOLDER: &str = "Ralphy";
/// Drive's own name for the top of "My Drive".
const DRIVE_ROOT: &str = "root";
/// Drive's multipart upload takes at most 5 MB; a larger file uses the resumable upload.
const MULTIPART_MAX: usize = 5 * 1024 * 1024;
const FIELDS: &str = "id,name,mimeType,size,createdTime,appProperties";
const LIST_FIELDS: &str = "nextPageToken,files(id,name,mimeType,size,createdTime,appProperties)";
const PAGE_SIZE: &str = "1000";
const LAYOUT: &[u8] = br#"{"layout":1}"#;
const BOUNDARY: &str = "ralphy-drive-part";
const AUTHORIZATION: &str = "Authorization";

/// One file of a `files.list` or `files.create` answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    id: String,
    name: String,
    mime_type: String,
    size: Option<String>,
    created_time: String,
    #[serde(default)]
    app_properties: BTreeMap<String, String>,
}

impl File {
    fn is_folder(&self) -> bool {
        self.mime_type == query::FOLDER
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileList {
    files: Vec<File>,
    next_page_token: Option<String>,
}

/// The calls of one verb, made with one access token. It has no `Debug`: it holds the token.
pub(crate) struct Session<'a> {
    pub(crate) agent: &'a ureq::Agent,
    pub(crate) api: &'a str,
    /// `Bearer <access token>`.
    pub(crate) bearer: String,
    pub(crate) body_cap: u64,
    /// True once `layout.json` is known to exist.
    pub(crate) layout_ready: &'a AtomicBool,
}

impl Session<'_> {
    pub(crate) fn create(
        &self,
        space: &Space,
        key: &Key,
        bytes: &[u8],
        meta: &Meta,
    ) -> Result<Object, StorageError> {
        self.ensure_layout()?;
        if !self.locate(space, key)?.is_empty() {
            return Err(StorageError::Refused(format!("{key} already exists")));
        }
        let (dirs, name) = split(key);
        let folder = self.folder_for_write(space, &dirs)?;
        to_object(self.upload(&folder, name, bytes, meta)?, key.clone())
    }

    pub(crate) fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        let dirs: Vec<&str> = prefix
            .rsplit_once('/')
            .map_or_else(Vec::new, |(dirs, _)| dirs.split('/').collect());
        let base = dirs.iter().fold(String::new(), |mut base, dir| {
            base.push_str(dir);
            base.push('/');
            base
        });
        let mut objects = Vec::new();
        for folder in self.folders_for_read(space, &dirs)? {
            self.walk(&folder, &base, prefix, &mut objects)?;
        }
        objects.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(objects)
    }

    pub(crate) fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        let file = self.first(space, key)?.ok_or(StorageError::NotFound)?;
        let url = format!("{}/drive/v3/files/{}", self.api, file.id);
        let answer = self
            .agent
            .get(&url)
            .query("alt", "media")
            .header(AUTHORIZATION, &self.bearer)
            .call();
        Ok(self.expect(answer, &url, "the download")?.body)
    }

    pub(crate) fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        self.first(space, key)?
            .map(|file| to_object(file, key.clone()))
            .transpose()
    }

    pub(crate) fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        let file = self.first(space, key)?.ok_or(StorageError::NotFound)?;
        let url = format!("{}/drive/v3/files/{}", self.api, file.id);
        let answer = self
            .agent
            .delete(&url)
            .header(AUTHORIZATION, &self.bearer)
            .call();
        self.expect(answer, &url, "the delete").map(|_| ())
    }

    /// Writes `layout.json` in `Ralphy/` when no file of that name is there yet.
    fn ensure_layout(&self) -> Result<(), StorageError> {
        if self.layout_ready.load(Ordering::Acquire) {
            return Ok(());
        }
        let (root, layout) = (Space::root(), Key::layout());
        if self.locate(&root, &layout)?.is_empty() {
            let folder = self.folder_for_write(&root, &[])?;
            self.upload(&folder, layout.as_str(), LAYOUT, &Meta::default())?;
        }
        self.layout_ready.store(true, Ordering::Release);
        Ok(())
    }

    /// Adds every file under `folder` whose key starts with `prefix`.
    fn walk(
        &self,
        folder: &str,
        path: &str,
        prefix: &str,
        out: &mut Vec<Object>,
    ) -> Result<(), StorageError> {
        for file in self.query(&query::children(folder))? {
            let path = format!("{path}{}", file.name);
            if !file.is_folder() {
                if path.starts_with(prefix) {
                    let key = Key::new(&path).map_err(|e| bad("a file name", &e))?;
                    out.push(to_object(file, key)?);
                }
                continue;
            }
            let dir = format!("{path}/");
            if dir.starts_with(prefix) || prefix.starts_with(&dir) {
                self.walk(&file.id, &dir, prefix, out)?;
            }
        }
        Ok(())
    }

    fn first(&self, space: &Space, key: &Key) -> Result<Option<File>, StorageError> {
        Ok(self.locate(space, key)?.into_iter().next())
    }

    /// The files of `key`, from every folder that has the key's path.
    fn locate(&self, space: &Space, key: &Key) -> Result<Vec<File>, StorageError> {
        let (dirs, name) = split(key);
        let parents = self.folders_for_read(space, &dirs)?;
        self.find(&parents, name, Kind::File)
    }

    /// The children named `name` of every parent, the oldest first.
    fn find(&self, parents: &[String], name: &str, kind: Kind) -> Result<Vec<File>, StorageError> {
        let mut found = Vec::new();
        for parent in parents {
            found.extend(self.query(&query::named(parent, name, kind))?);
        }
        found.sort_by(|a, b| (&a.created_time, &a.id).cmp(&(&b.created_time, &b.id)));
        Ok(found)
    }

    /// Every folder at the path, since two daemons may each have made one.
    fn folders_for_read(&self, space: &Space, dirs: &[&str]) -> Result<Vec<String>, StorageError> {
        let mut ids = vec![DRIVE_ROOT.to_owned()];
        for name in folder_path(space, dirs) {
            if ids.is_empty() {
                break;
            }
            ids = self
                .find(&ids, name, Kind::Folder)?
                .into_iter()
                .map(|f| f.id)
                .collect();
        }
        Ok(ids)
    }

    /// The oldest folder at each step of the path, made where it is missing.
    fn folder_for_write(&self, space: &Space, dirs: &[&str]) -> Result<String, StorageError> {
        let mut id = DRIVE_ROOT.to_owned();
        for name in folder_path(space, dirs) {
            id = match self
                .find(&[id.clone()], name, Kind::Folder)?
                .into_iter()
                .next()
            {
                Some(folder) => folder.id,
                None => self.make_folder(&id, name)?.id,
            };
        }
        Ok(id)
    }

    fn query(&self, q: &str) -> Result<Vec<File>, StorageError> {
        let url = format!("{}/drive/v3/files", self.api);
        let mut files = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut request = self
                .agent
                .get(&url)
                .query("q", q)
                .query("fields", LIST_FIELDS)
                .query("pageSize", PAGE_SIZE)
                .header(AUTHORIZATION, &self.bearer);
            if let Some(token) = &page {
                request = request.query("pageToken", token);
            }
            let reply = self.expect(request.call(), &url, "the file list")?;
            let list: FileList = reply.json("the file list answer")?;
            files.extend(list.files);
            page = list.next_page_token;
            if page.is_none() {
                return Ok(files);
            }
        }
    }

    fn make_folder(&self, parent: &str, name: &str) -> Result<File, StorageError> {
        let url = format!("{}/drive/v3/files", self.api);
        let metadata = json!({ "name": name, "mimeType": query::FOLDER, "parents": [parent] });
        let answer = self
            .agent
            .post(&url)
            .query("fields", FIELDS)
            .header(AUTHORIZATION, &self.bearer)
            .content_type("application/json; charset=UTF-8")
            .send(to_json(&metadata)?);
        self.expect(answer, &url, "the folder create")?
            .json("the folder create answer")
    }

    fn upload(
        &self,
        folder: &str,
        name: &str,
        bytes: &[u8],
        meta: &Meta,
    ) -> Result<File, StorageError> {
        let metadata = json!({ "name": name, "parents": [folder], "appProperties": meta.pairs() });
        if bytes.len() <= MULTIPART_MAX {
            self.multipart(&metadata, bytes)
        } else {
            self.resumable(&metadata, bytes)
        }
    }

    fn multipart(&self, metadata: &Value, bytes: &[u8]) -> Result<File, StorageError> {
        let url = format!("{}/upload/drive/v3/files", self.api);
        let boundary = boundary_for(bytes);
        let body = multipart_body(&boundary, &to_json(metadata)?, bytes);
        let answer = self
            .agent
            .post(&url)
            .query("uploadType", "multipart")
            .query("fields", FIELDS)
            .header(AUTHORIZATION, &self.bearer)
            .content_type(format!("multipart/related; boundary={boundary}"))
            .send(&body[..]);
        self.expect(answer, &url, "the upload")?
            .json("the upload answer")
    }

    fn resumable(&self, metadata: &Value, bytes: &[u8]) -> Result<File, StorageError> {
        let url = format!("{}/upload/drive/v3/files", self.api);
        let answer = self
            .agent
            .post(&url)
            .query("uploadType", "resumable")
            .query("fields", FIELDS)
            .header(AUTHORIZATION, &self.bearer)
            .header("X-Upload-Content-Length", &bytes.len().to_string())
            .content_type("application/json; charset=UTF-8")
            .send(to_json(metadata)?);
        let started = self.expect(answer, &url, "the upload start")?;
        let session = started.location.ok_or_else(|| {
            StorageError::BadAnswer("the upload start answer has no location".to_owned())
        })?;
        http::check_base(&session)?;
        let answer = self
            .agent
            .put(&session)
            .header(AUTHORIZATION, &self.bearer)
            .content_type("application/octet-stream")
            .send(bytes);
        self.expect(answer, &url, "the upload")?
            .json("the upload answer")
    }

    /// Reads an answer under the body cap; anything but a 2xx is the error it means.
    fn expect(
        &self,
        answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
        url: &str,
        what: &str,
    ) -> Result<Reply, StorageError> {
        let reply = http::read_capped(answer, url, self.body_cap)?;
        if reply.is_success() {
            Ok(reply)
        } else {
            Err(failure(&reply, what))
        }
    }
}

/// The error a failed Drive answer means. Only the status and the reasons are kept.
fn failure(reply: &Reply, what: &str) -> StorageError {
    #[derive(Deserialize)]
    struct Reason {
        reason: String,
    }
    #[derive(Deserialize)]
    struct Detail {
        #[serde(default)]
        errors: Vec<Reason>,
    }
    #[derive(Deserialize)]
    struct Failure {
        error: Detail,
    }
    let reasons: Vec<String> = serde_json::from_slice::<Failure>(&reply.body).map_or_else(
        |_| Vec::new(),
        |f| f.error.errors.into_iter().map(|r| r.reason).collect(),
    );
    match reply.status {
        401 => StorageError::NotConnected,
        404 => StorageError::NotFound,
        _ if reasons.iter().any(|r| r == "storageQuotaExceeded") => StorageError::QuotaFull,
        status => {
            StorageError::Refused(format!("{what} answered {status}: {}", reasons.join(", ")))
        }
    }
}

fn bad(what: &str, error: &dyn std::fmt::Display) -> StorageError {
    StorageError::BadAnswer(format!("{what}: {error}"))
}

fn to_object(file: File, key: Key) -> Result<Object, StorageError> {
    let size = file
        .size
        .as_deref()
        .unwrap_or("0")
        .parse::<u64>()
        .map_err(|e| bad("the file size", &e))?;
    let created = file
        .created_time
        .parse::<jiff::Timestamp>()
        .map_err(|e| bad("the file time", &e))?;
    let meta = Meta::new(file.app_properties).map_err(|e| bad("the file properties", &e))?;
    Ok(Object {
        key,
        size,
        created,
        meta,
    })
}

/// The folders of a key and its file name.
fn split(key: &Key) -> (Vec<&str>, &str) {
    match key.as_str().rsplit_once('/') {
        Some((dirs, name)) => (dirs.split('/').collect(), name),
        None => (Vec::new(), key.as_str()),
    }
}

/// `Ralphy`, the space (none for the root) and the folders of a key.
fn folder_path<'a>(space: &'a Space, dirs: &[&'a str]) -> Vec<&'a str> {
    let space = Some(space.as_str()).filter(|s| !s.is_empty());
    std::iter::once(ROOT_FOLDER)
        .chain(space)
        .chain(dirs.iter().copied())
        .collect()
}

fn to_json(value: &Value) -> Result<Vec<u8>, StorageError> {
    serde_json::to_vec(value).map_err(|e| StorageError::Refused(format!("the metadata: {e}")))
}

/// A boundary that does not occur in the bytes.
fn boundary_for(bytes: &[u8]) -> String {
    (0..=u32::MAX)
        .map(|n| format!("{BOUNDARY}-{n}"))
        .find(|b| !bytes.windows(b.len()).any(|w| w == b.as_bytes()))
        .unwrap_or_else(|| BOUNDARY.to_owned())
}

fn multipart_body(boundary: &str, metadata: &[u8], bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len() + metadata.len() + 200);
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(metadata);
    body.extend_from_slice(
        format!("\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}
