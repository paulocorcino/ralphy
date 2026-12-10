//! The vault model: entries, versions and the limits, on bodies in memory.

use crate::vault::body::{Body, EntryState};
use crate::vault::entries::{
    self, Captured, EntryError, Snapshot, EARLIER_VERSIONS, ENTRY_LIMIT, VAULT_LIMIT,
};

const MIB: usize = 1024 * 1024;

/// A time `n` seconds after a fixed start, in RFC 3339.
fn at(n: u32) -> String {
    format!("2026-12-10T12:{:02}:{:02}Z", n / 60, n % 60)
}

fn snap<'a>(content: &'a [u8], time: &'a str) -> Snapshot<'a> {
    Snapshot {
        content,
        executable: false,
        time,
    }
}

/// `size` bytes, all equal to `fill`.
fn bytes(size: usize, fill: u8) -> Vec<u8> {
    vec![fill; size]
}

fn entry<'a>(body: &'a Body, path: &str) -> &'a crate::vault::body::Entry {
    body.entries
        .iter()
        .find(|e| e.path == path)
        .unwrap_or_else(|| panic!("no entry for {path}"))
}

fn current(body: &Body, path: &str) -> Vec<u8> {
    let last = entry(body, path)
        .versions
        .last()
        .expect("a current version");
    last.content.clone()
}

#[test]
fn a_version_is_recorded_only_when_the_hash_changes() {
    let mut body = Body::default();
    let added = entries::add(&mut body, "config/a.env", snap(b"one", &at(1))).expect("add");
    assert_eq!(added, Captured::Recorded { dropped: 0 });
    let same = entries::capture(&mut body, "config/a.env", snap(b"one", &at(2))).expect("same");
    assert_eq!(same, Captured::Unchanged);
    assert_eq!(entry(&body, "config/a.env").versions.len(), 1);
    let new = entries::capture(&mut body, "config/a.env", snap(b"two", &at(3))).expect("new");
    assert_eq!(new, Captured::Recorded { dropped: 0 });
    let versions = &entry(&body, "config/a.env").versions;
    assert_eq!(versions.len(), 2);
    let last = versions.last().expect("a current version");
    assert_eq!(last.content, b"two");
    assert_eq!(last.size, 3);
    assert_eq!(last.time, at(3));
    // SHA-256 of "two".
    assert_eq!(
        last.hash,
        "3fc4ccfe745870e2c0d99f71f30ff0656c8dedd41cc1d7d3d376b0dbe685e2f3"
    );
}

#[test]
fn ten_earlier_versions_are_kept_per_entry() {
    assert_eq!(EARLIER_VERSIONS, 10);
    let mut body = Body::default();
    entries::add(&mut body, "a.txt", snap(b"content 0", &at(0))).expect("add");
    for n in 1..=12 {
        let content = format!("content {n}");
        entries::capture(&mut body, "a.txt", snap(content.as_bytes(), &at(n))).expect("capture");
    }
    let versions = &entry(&body, "a.txt").versions;
    assert_eq!(versions.len(), 11);
    assert_eq!(versions.first().expect("oldest").content, b"content 2");
    assert_eq!(versions.last().expect("current").content, b"content 12");
}

#[test]
fn a_file_over_2_mb_is_refused() {
    assert_eq!(ENTRY_LIMIT, 2 * 1024 * 1024);
    let mut body = Body::default();
    let over = bytes(2 * MIB + 1, b'x');
    let err = entries::add(&mut body, "big.bin", snap(&over, &at(1))).expect_err("refused");
    assert_eq!(err, EntryError::TooLarge);
    assert_eq!(body.entries, Vec::new());
    let exact = bytes(2 * MIB, b'x');
    entries::add(&mut body, "big.bin", snap(&exact, &at(2))).expect("2 MB fits");
}

#[test]
fn an_entry_that_grows_over_2_mb_keeps_its_last_good_version() {
    let mut body = Body::default();
    entries::add(&mut body, "grows.bin", snap(b"small", &at(1))).expect("add");
    let over = bytes(2 * MIB + 1, b'y');
    let err = entries::capture(&mut body, "grows.bin", snap(&over, &at(2))).expect_err("refused");
    assert_eq!(err, EntryError::TooLarge);
    let grown = entry(&body, "grows.bin");
    assert_eq!(grown.state, EntryState::OverLimit);
    assert_eq!(grown.versions.len(), 1);
    assert_eq!(current(&body, "grows.bin"), b"small");
    entries::capture(&mut body, "grows.bin", snap(b"small again", &at(3))).expect("fits");
    assert_eq!(entry(&body, "grows.bin").state, EntryState::Current);
}

#[test]
fn a_vault_past_20_mb_drops_the_oldest_earlier_versions_first() {
    assert_eq!(VAULT_LIMIT, 20 * 1024 * 1024);
    let mut body = Body::default();
    // "b" comes first in the body, but its earlier version is younger than the one of "a".
    entries::add(&mut body, "b", snap(&bytes(2 * MIB, 1), &at(2))).expect("b1");
    entries::add(&mut body, "a", snap(&bytes(2 * MIB, 2), &at(1))).expect("a1");
    entries::capture(&mut body, "b", snap(&bytes(2 * MIB, 3), &at(5))).expect("b2");
    entries::capture(&mut body, "a", snap(&bytes(2 * MIB, 4), &at(6))).expect("a2");
    for (n, path) in ["c", "d", "e", "f", "g", "h"].into_iter().enumerate() {
        let fill = u8::try_from(10 + n).expect("small");
        let time = at(u32::try_from(10 + n).expect("small"));
        let added = entries::add(&mut body, path, snap(&bytes(2 * MIB, fill), &time));
        assert_eq!(added, Ok(Captured::Recorded { dropped: 0 }), "{path}");
    }
    // 20 MB now: 8 current values and 2 earlier versions.
    let captured = entries::capture(&mut body, "c", snap(&bytes(2 * MIB, 99), &at(30)));
    assert_eq!(captured, Ok(Captured::Recorded { dropped: 1 }));
    assert_eq!(
        entry(&body, "a").versions.len(),
        1,
        "the oldest earlier version goes"
    );
    assert_eq!(
        entry(&body, "b").versions.len(),
        2,
        "a younger earlier version stays"
    );
    assert_eq!(entry(&body, "c").versions.len(), 2);
    assert_eq!(current(&body, "a"), bytes(2 * MIB, 4));
    assert_eq!(current(&body, "b"), bytes(2 * MIB, 3));
    assert_eq!(current(&body, "c"), bytes(2 * MIB, 99));
    assert_eq!(body.entries.len(), 8);
    let total: u64 = body
        .entries
        .iter()
        .flat_map(|e| &e.versions)
        .map(|v| v.size)
        .sum();
    assert!(total <= VAULT_LIMIT);
}

#[test]
fn current_values_past_20_mb_refuse_the_capture_and_mark_the_entry() {
    let mut body = Body::default();
    for n in 0..9u8 {
        let path = format!("full-{n}");
        let time = at(u32::from(n));
        entries::add(&mut body, &path, snap(&bytes(2 * MIB, n), &time)).expect("fill");
    }
    entries::add(&mut body, "small", snap(&bytes(MIB, 50), &at(20))).expect("small");
    entries::add(&mut body, "other", snap(&bytes(MIB, 51), &at(21))).expect("other");
    let before = body.clone();
    let grown = entries::capture(&mut body, "small", snap(&bytes(2 * MIB, 52), &at(22)));
    assert_eq!(grown, Err(EntryError::VaultFull));
    let small = entry(&body, "small");
    assert_eq!(small.state, EntryState::OverLimit);
    assert_eq!(small.versions, entry(&before, "small").versions);
    for kept in &before.entries {
        assert_eq!(
            current(&body, &kept.path),
            current(&before, &kept.path),
            "{}",
            kept.path
        );
    }
    let new = entries::add(&mut body, "new", snap(b"x", &at(23)));
    assert_eq!(new, Err(EntryError::VaultFull));
    assert_eq!(body.entries.len(), before.entries.len());
}

#[test]
fn a_missing_file_marks_its_entry_missing_on_disk() {
    let mut body = Body::default();
    entries::add(&mut body, "gone.env", snap(b"kept", &at(1))).expect("add");
    assert!(entries::mark_missing(&mut body, "gone.env"));
    let gone = entry(&body, "gone.env");
    assert_eq!(gone.state, EntryState::Missing);
    assert_eq!(gone.versions.len(), 1);
    assert_eq!(current(&body, "gone.env"), b"kept");
    assert!(!entries::mark_missing(&mut body, "never-added.env"));
    entries::capture(&mut body, "gone.env", snap(b"kept", &at(2))).expect("back");
    assert_eq!(entry(&body, "gone.env").state, EntryState::Current);
}

#[test]
fn remove_takes_the_entry_out_of_the_body() {
    let mut body = Body::default();
    entries::add(&mut body, "a.env", snap(b"a", &at(1))).expect("add a");
    entries::add(&mut body, "b.env", snap(b"b", &at(2))).expect("add b");
    assert!(entries::remove(&mut body, "a.env"));
    assert!(body.entries.iter().all(|e| e.path != "a.env"));
    assert_eq!(body.entries.len(), 1);
    assert!(!entries::remove(&mut body, "a.env"));
    let err = entries::capture(&mut body, "a.env", snap(b"a", &at(3))).expect_err("no entry");
    assert_eq!(err, EntryError::NoEntry);
}
