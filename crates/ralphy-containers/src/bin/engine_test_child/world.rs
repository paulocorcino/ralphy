//! An engine whose objects can go: `--world <file>` is a JSON file with the lists
//! `containers`, `images`, `volumes` and `networks`, as the engine writes them, and each
//! stop and each `DELETE` changes it. It refuses what the three engines refuse without
//! force (measured), and with force it refuses nothing.
//!
//! An entry has more fields, which no answer shows: `Inspect` is added to its inspect
//! answer and `Libpod` is its answer in the own API of Podman. `StopMs` is how long the
//! stop of a container takes, and `OnStop` a container that is there after it.
//! `OnStopVolume` is a volume that is there after it, in place of one with its name, and
//! `Survives` keeps a container made with `--rm`.
//! `Refuses` makes the engine keep a container that is stopped, and `wslc` a network.
//! `LeavingMs` is the time that another call still needs to remove the container after a
//! `DELETE`. `MadeByApi` is an object that `wslc` does not know. `History` is that
//! of an image. `GoneAfterLists` is after how many lists of the volumes another program
//! removes that volume. `CreatedAfterLists` is after how many it is another one, and its
//! `CreatedAt` then. `MovedTags` the ID of the image that a tag names by now.
//! `TagsAfterLists` is after how many lists of the images it has other tags, and which.
//! `OnHistory` is a container that comes while the history of that image is read.

use std::fs::OpenOptions;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::{fail, note, split_version, Asked};

type Answer = (u16, Vec<u8>);

const OWN: [&str; 16] = [
    "Inspect",
    "Libpod",
    "StopMs",
    "OnStop",
    "Refuses",
    "MadeByApi",
    "LeavingMs",
    "GoneAt",
    "OnStopVolume",
    "GoneAfterLists",
    "CreatedAfterLists",
    "Survives",
    "History",
    "MovedTags",
    "TagsAfterLists",
    "OnHistory",
];

/// The answer to the request `line`, or `None` when it is about nothing of the world.
pub(super) fn answer(asked: &Asked, line: &str) -> Option<Answer> {
    let file = asked.world.as_ref()?;
    let (method, target) = line.split_once(' ')?;
    if asked.refuses(target) {
        return None;
    }
    let path = split_version(target).1.trim_start_matches('/');
    let (path, is_podman) = match path.strip_prefix("libpod/") {
        Some(path) => (path, true),
        None => (path, false),
    };
    let query = target.split_once('?').map_or("", |(_, query)| query);
    if method == "POST" {
        wait_for_the_stop(file, path);
    }
    let answered = changed(file, |world| match method {
        "GET" if is_podman => podman(world, path),
        "GET" => {
            let answer = read(world, path, asked.api == "1.40");
            match path {
                "volumes" => volumes_were_listed(world),
                "images/json" => images_were_listed(world),
                _ => container_came(world, path),
            }
            answer
        }
        "POST" => stop(world, path),
        "DELETE" => delete(world, path, query, asked.api == "1.40"),
        _ => None,
    });
    answered.map(|(status, body)| match status {
        // A client reads the body of a 204 as the start of the next answer.
        204 => (status, Vec::new()),
        _ => (status, body.to_string().into_bytes()),
    })
}

/// `wslc <object> remove <id>`.
pub(super) fn by_program(asked: &Asked, object: &str, id: &str) -> io::Result<()> {
    note(&asked.log, &format!("wslc {object} remove {id}"))?;
    let Some(file) = &asked.world else {
        return Ok(());
    };
    let list = format!("{object}s");
    let done = changed(file, |world| {
        let known = find(world, &list, id)?;
        if at(known, "/MadeByApi") == true {
            return None;
        }
        if at(known, "/Refuses") == true {
            return Some((409, Value::Null));
        }
        delete(world, &format!("{list}/{id}"), "", false)
    });
    match done {
        Some((204, _)) => Ok(()),
        Some(_) => fail("in use. Error code: ERROR_SHARING_VIOLATION"),
        None => fail("not found"),
    }
}

/// Runs `change` on the world, which no other process has at that time.
fn changed<T>(file: &Path, change: impl FnOnce(&mut Value) -> T) -> T {
    // The system frees the lock of a process that is ended.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(file.with_extension("lock"));
    let held = lock.and_then(|lock| lock.lock().map(|()| lock));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut world: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if let Some(containers) = list_mut(&mut world, "containers") {
        containers.retain(|one| at(one, "/GoneAt").as_u64().is_none_or(|at| now_ms() < at));
    }
    let done = change(&mut world);
    // A test that cannot write its world fails at the next read.
    let written = std::fs::write(file, world.to_string());
    assert!(written.is_ok() && held.is_ok(), "the world is a file");
    done
}

/// What `object` has at `path`, or null.
fn at<'a>(object: &'a Value, path: &str) -> &'a Value {
    object.pointer(path).unwrap_or(&Value::Null)
}

fn put(object: &mut Value, name: &str, value: Value) {
    if let Some(fields) = object.as_object_mut() {
        fields.insert(name.to_owned(), value);
    }
}

fn list_mut<'a>(object: &'a mut Value, name: &str) -> Option<&'a mut Vec<Value>> {
    object.get_mut(name)?.as_array_mut()
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

fn list<'a>(world: &'a Value, name: &str) -> &'a [Value] {
    at(world, &format!("/{name}"))
        .as_array()
        .map_or(&[], Vec::as_slice)
}

fn plain(id: &str) -> &str {
    id.trim_start_matches("sha256:")
}

fn names(image: &Value) -> Vec<&str> {
    let tags = at(image, "/RepoTags").as_array();
    tags.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn is_named(object: &Value, id: &str) -> bool {
    let own = [at(object, "/Id"), at(object, "/Name")];
    own.iter()
        .any(|own| own.as_str().map(plain) == Some(plain(id)))
        || names(object).contains(&id)
}

fn find<'a>(world: &'a Value, name: &str, id: &str) -> Option<&'a Value> {
    list(world, name).iter().find(|object| is_named(object, id))
}

/// The object that a removal takes for `id`. Podman takes the only volume whose name starts
/// with it when none has that name (3.4.4, measured).
fn find_as<'a>(world: &'a Value, name: &str, id: &str, is_podman: bool) -> Option<&'a Value> {
    let exact = find(world, name, id);
    if exact.is_some() || !is_podman || name != "volumes" {
        return exact;
    }
    let starts = |one: &&Value| {
        at(one, "/Name")
            .as_str()
            .is_some_and(|own| own.starts_with(id))
    };
    let mut like = list(world, name).iter().filter(starts);
    like.next().filter(|_| like.next().is_none())
}

/// One line of its own, when the test gives none.
fn history(image: &Value) -> Value {
    let own = at(image, "/History");
    if own.is_null() {
        let line = json!({
            "Id": "<missing>", "Created": 1, "CreatedBy": at(image, "/Id"), "Tags": null,
            "Size": 1, "Comment": "",
        });
        return json!([line]);
    }
    own.clone()
}

/// Without the fields that only the test reads.
fn shown(object: &Value) -> Value {
    let mut object = object.clone();
    if let Some(fields) = object.as_object_mut() {
        fields.retain(|name, _| !OWN.contains(&name.as_str()));
    }
    object
}

fn not_found() -> (u16, Value) {
    (404, json!({ "message": "no such object" }))
}

fn read(world: &Value, path: &str, is_podman: bool) -> Option<(u16, Value)> {
    let every = |name: &str| list(world, name).iter().map(shown).collect::<Vec<_>>();
    let body = match path {
        "containers/json" => {
            let mut every = every("containers");
            if is_podman {
                for one in &mut every {
                    put(one, "Mounts", Value::Null);
                }
            }
            json!(every)
        }
        "images/json" => json!(every("images")),
        "networks" => json!(every("networks")),
        "volumes" => json!({ "Volumes": every("volumes"), "Warnings": null }),
        _ => return one(world, path),
    };
    Some((200, body))
}

/// Another program removes a volume, or makes it again, right after its last list.
fn volumes_were_listed(world: &mut Value) {
    let Some(volumes) = list_mut(world, "volumes") else {
        return;
    };
    for volume in volumes.iter_mut() {
        if let Some(lists) = at(volume, "/GoneAfterLists").as_u64() {
            put(volume, "GoneAfterLists", json!(lists.saturating_sub(1)));
        }
        let again = at(volume, "/CreatedAfterLists").clone();
        if let Some(lists) = at(&again, "/0").as_u64() {
            let left = lists.saturating_sub(1);
            put(volume, "CreatedAfterLists", json!([left, at(&again, "/1")]));
            if left == 0 {
                put(volume, "CreatedAt", at(&again, "/1").clone());
            }
        }
    }
    volumes.retain(|volume| at(volume, "/GoneAfterLists") != 0);
}

/// Another program gives an image other tags right after its last list.
fn images_were_listed(world: &mut Value) {
    for image in list_mut(world, "images").into_iter().flatten() {
        let then = at(image, "/TagsAfterLists").clone();
        if let Some(lists) = at(&then, "/0").as_u64() {
            put(
                image,
                "TagsAfterLists",
                json!([lists.saturating_sub(1), at(&then, "/1")]),
            );
            if lists == 1 {
                put(image, "RepoTags", at(&then, "/1").clone());
            }
        }
    }
}

/// Another program makes a container while the history at `path` is read.
fn container_came(world: &mut Value, path: &str) {
    let image = path.strip_prefix("images/");
    let image = image.and_then(|path| find(world, "images", path.strip_suffix("/history")?));
    let new = image.map_or(Value::Null, |image| at(image, "/OnHistory").clone());
    if let Some(containers) = list_mut(world, "containers").filter(|_| !new.is_null()) {
        containers.push(new);
    }
}

/// One object. The inspect answer of a container is its `Inspect` with its mounts.
fn one(world: &Value, path: &str) -> Option<(u16, Value)> {
    let (name, id) = path.split_once('/')?;
    list(world, name).first()?;
    if let Some(id) = id.strip_suffix("/history").filter(|_| name == "images") {
        return Some(find(world, name, id).map_or_else(not_found, |image| (200, history(image))));
    }
    let id = id.strip_suffix("/json").unwrap_or(id);
    let id = id.replace("%2F", "/").replace("%3A", ":");
    if !["containers", "images", "networks", "volumes"].contains(&name) {
        return None;
    }
    let Some(found) = find(world, name, &id) else {
        return Some(not_found());
    };
    if name == "images" {
        // Its inspect answer has other forms of the other fields.
        let moved = at(found, "/MovedTags").get(&id);
        return Some((200, json!({ "Id": moved.unwrap_or(at(found, "/Id")) })));
    }
    if name != "containers" {
        return Some((200, shown(found)));
    }
    let mut body = at(found, "/Inspect").clone();
    if body.is_null() {
        body = json!({});
    }
    put(&mut body, "Id", at(found, "/Id").clone());
    put(&mut body, "Name", at(found, "/Names/0").clone());
    put(&mut body, "Mounts", at(found, "/Mounts").clone());
    Some((200, body))
}

fn podman(world: &Value, path: &str) -> Option<(u16, Value)> {
    let (name, id) = path.strip_suffix("/json")?.split_once('/')?;
    Some(match find(world, name, id) {
        Some(found) if at(found, "/Libpod").is_null() => (200, json!({})),
        Some(found) => (200, at(found, "/Libpod").clone()),
        None => not_found(),
    })
}

/// The container that `path` stops.
fn stopped(path: &str) -> Option<&str> {
    path.strip_prefix("containers/")?.strip_suffix("/stop")
}

/// It does not hold the world while the program of the container ends.
fn wait_for_the_stop(file: &Path, path: &str) {
    let Some(id) = stopped(path) else {
        return;
    };
    let ms = changed(file, |world| {
        let found = find(world, "containers", id);
        found.and_then(|found| at(found, "/StopMs").as_u64())
    });
    std::thread::sleep(Duration::from_millis(ms.unwrap_or(0)));
}

fn stop(world: &mut Value, path: &str) -> Option<(u16, Value)> {
    let id = stopped(path)?;
    let Some(found) = find(world, "containers", id).cloned() else {
        return Some(not_found());
    };
    let is_removed = at(&found, "/Inspect/HostConfig/AutoRemove") == true;
    if is_removed && at(&found, "/Survives") != true {
        drop_from(world, "containers", id);
        let mounts = at(&found, "/Mounts")
            .as_array()
            .cloned()
            .unwrap_or_default();
        for volume in mounts
            .iter()
            .filter_map(|mount| at(mount, "/Name").as_str())
        {
            let is_own = find(world, "volumes", volume).is_some_and(|volume| {
                !at(volume, "/Labels/com.docker.volume.anonymous").is_null()
                    || at(volume, "/Libpod/Anonymous") == true
            });
            if is_own && users(world, "volumes", volume).is_empty() {
                drop_from(world, "volumes", volume);
            }
        }
    }
    let every = list_mut(world, "containers")?;
    for one in every.iter_mut().filter(|one| is_named(one, id)) {
        put(one, "State", json!("exited"));
    }
    if !at(&found, "/OnStop").is_null() {
        every.push(at(&found, "/OnStop").clone());
    }
    let volume = at(&found, "/OnStopVolume");
    if let Some(name) = at(volume, "/Name").as_str() {
        drop_from(world, "volumes", name);
        list_mut(world, "volumes")?.push(volume.clone());
    }
    Some((204, Value::Null))
}

fn drop_from(world: &mut Value, name: &str, id: &str) {
    if let Some(list) = list_mut(world, name) {
        list.retain(|object| !is_named(object, id));
    }
}

/// The states of the containers that use the object `id`.
fn users(world: &Value, name: &str, id: &str) -> Vec<String> {
    let is_user = |one: &&Value| match name {
        "volumes" => {
            let mounts = at(one, "/Mounts").as_array();
            mounts.is_some_and(|mounts| mounts.iter().any(|mount| at(mount, "/Name") == id))
        }
        "networks" => {
            let networks = at(one, "/NetworkSettings/Networks").as_object();
            networks
                .is_some_and(|networks| networks.values().any(|one| at(one, "/NetworkID") == id))
        }
        _ => at(one, "/ImageID").as_str().map(plain) == Some(plain(id)),
    };
    let users = list(world, "containers").iter().filter(is_user);
    users
        .filter_map(|one| Some(at(one, "/State").as_str()?.to_owned()))
        .collect()
}

/// Why the engine refuses to remove the object when nothing forces it.
fn refusal(world: &Value, name: &str, id: &str, found: &Value) -> Option<(u16, &'static str)> {
    let states = users(world, name, id);
    match name {
        "containers" if at(found, "/State") == "running" => Some((409, "container is running")),
        "containers" => at(found, "/Refuses").as_bool().map(|_| (500, "it stays")),
        "networks" => {
            let runs = states.iter().any(|state| state == "running");
            runs.then_some((403, "has active endpoints"))
        }
        "volumes" => (!states.is_empty()).then_some((409, "volume is in use")),
        _ => {
            let is_id = at(found, "/Id").as_str().map(plain) == Some(plain(id));
            let tags = names(found).len();
            let is_last = tags < 2;
            if is_id && !is_last {
                return Some((409, "image is referenced in multiple repositories"));
            }
            let id = at(found, "/Id").as_str().unwrap_or_default();
            let is_used = !users(world, name, id).is_empty();
            (is_last && is_used).then_some((409, "image is being used by a container"))
        }
    }
}

fn delete(world: &mut Value, path: &str, query: &str, is_podman: bool) -> Option<(u16, Value)> {
    let (name, id) = path.split_once('/')?;
    let id = id.replace("%2F", "/").replace("%3A", ":");
    let Some(found) = find_as(world, name, &id, is_podman).cloned() else {
        return Some(not_found());
    };
    if let Some(ms) = at(&found, "/LeavingMs").as_u64() {
        let every = list_mut(world, name)?;
        for one in every.iter_mut().filter(|one| is_named(one, &id)) {
            put(one, "GoneAt", json!(now_ms() + ms));
        }
        let words = "removal of container x is already in progress";
        return Some((409, json!({ "message": words })));
    }
    if !query.contains("force=true") {
        if let Some((status, words)) = refusal(world, name, &id, &found) {
            return Some((status, json!({ "message": words })));
        }
    }
    if name != "images" {
        let own = found.get("Id").unwrap_or(at(&found, "/Name"));
        let own = own.as_str().unwrap_or(&id);
        drop_from(world, name, own);
        return Some((204, Value::Null));
    }
    if names(&found).len() > 1 {
        for image in list_mut(world, "images")? {
            if let Some(tags) = list_mut(image, "RepoTags") {
                tags.retain(|tag| *tag != id.as_str());
            }
        }
        return Some((200, json!([{ "Untagged": id }])));
    }
    let own = at(&found, "/Id").as_str().unwrap_or_default();
    drop_from(world, "images", own);
    let parent = at(&found, "/ParentId").as_str().unwrap_or_default();
    let prunes = is_podman || !query.contains("noprune=true");
    let is_untagged = find(world, "images", parent).is_some_and(|image| names(image).is_empty());
    if prunes && is_untagged {
        drop_from(world, "images", parent);
    }
    Some((200, json!([{ "Deleted": own }])))
}
