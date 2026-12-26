//! The vault header: version 1 files still open, version 2 carries the vault id, and version 3
//! says that the identity was replaced.

use super::{fixture_body, fixture_path, FIXTURE_PASSWORD};
use crate::vault::body::{Body, Entry, Version};
use crate::vault::entries::{EARLIER_VERSIONS, ENTRY_LIMIT, VAULT_LIMIT};
use crate::vault::format::{self, VaultError, HEADER_V1, HEADER_V2, HEADER_V3, SEALED_VAULT_LIMIT};

fn version_1_fixture() -> Vec<u8> {
    let bytes = std::fs::read(fixture_path()).expect("read the fixture");
    assert!(
        bytes.starts_with(HEADER_V1),
        "the fixture is a version 1 vault"
    );
    bytes
}

/// The id text of a version 2 header.
fn header_id(bytes: &[u8]) -> String {
    let rest = bytes.strip_prefix(HEADER_V2).expect("a version 2 header");
    let line = rest.split(|b| *b == b'\n').next().expect("a first line");
    String::from_utf8(line.to_vec()).expect("the id is text")
}

#[test]
fn a_version_1_vault_opens() {
    let opened = format::open(&version_1_fixture(), FIXTURE_PASSWORD).expect("open");
    assert_eq!(opened.body, fixture_body());
}

#[test]
fn every_header_version_opens() {
    let v1 = version_1_fixture();
    let opened = format::open(&v1, FIXTURE_PASSWORD).expect("open version 1");
    let v2 = format::write_body(&v1, &opened.identity, &opened.body).expect("version 2");
    assert!(v2.starts_with(HEADER_V2));
    let v3 = format::replace_identity(&v2, &opened.body, FIXTURE_PASSWORD).expect("version 3");
    // A body write and a password change keep the version.
    let written = format::write_body(&v3.bytes, &v3.identity, &opened.body).expect("write");
    let changed =
        format::change_password(&written, &v3.identity, FIXTURE_PASSWORD).expect("change");
    for bytes in [&v3.bytes, &written, &changed] {
        assert!(bytes.starts_with(HEADER_V3));
        assert_eq!(
            format::vault_id(bytes).unwrap(),
            format::vault_id(&v2).unwrap()
        );
    }
    for (bytes, replaced) in [(&v1, false), (&v2, false), (&changed, true)] {
        let opened = format::open(bytes, FIXTURE_PASSWORD).expect("it opens");
        assert_eq!(opened.body, fixture_body());
        assert_eq!(format::identity_was_replaced(bytes).unwrap(), replaced);
    }
}

#[test]
fn the_next_write_gives_version_2_and_keeps_its_id() {
    let v1 = version_1_fixture();
    let opened = format::open(&v1, FIXTURE_PASSWORD).expect("open");
    let first = format::write_body(&v1, &opened.identity, &opened.body).expect("first write");
    let id = header_id(&first);
    let parsed = uuid::Uuid::parse_str(&id).expect("the id is a UUID");
    assert_eq!(parsed.get_version_num(), 4);
    assert_eq!(
        parsed.hyphenated().to_string(),
        id,
        "lowercase and hyphenated"
    );
    let second =
        format::write_body(&first, &opened.identity, &Body::default()).expect("second write");
    assert_eq!(header_id(&second), id);
    assert_eq!(
        format::open(&second, FIXTURE_PASSWORD).expect("open").body,
        Body::default()
    );
}

#[test]
fn a_header_with_a_bad_vault_id_is_not_a_vault() {
    let password = "correct-horse-vault-bad-id";
    let bytes = format::create(password, &Body::default())
        .expect("create")
        .bytes;
    let mut bad = HEADER_V2.to_vec();
    bad.extend_from_slice(b"not-a-uuid-not-a-uuid-not-a-uuid-xyz");
    bad.extend_from_slice(&bytes[HEADER_V2.len() + 36..]);
    let err = format::open(&bad, password).expect_err("must fail");
    assert!(matches!(err, VaultError::NotAVault), "{err:?}");
}

#[test]
fn the_vault_id_is_read_without_the_password() {
    let bytes = format::create("correct-horse-vault-read-id", &Body::default())
        .expect("create")
        .bytes;
    let id = format::vault_id(&bytes).expect("a vault").expect("an id");
    assert_eq!(id.to_string(), header_id(&bytes));
    assert_eq!(
        format::vault_id(&version_1_fixture()).expect("a vault"),
        None
    );
}

#[test]
fn a_password_change_keeps_the_vault_id() {
    let created = format::create("correct-horse-vault-id-old", &Body::default()).expect("create");
    let changed = format::change_password(
        &created.bytes,
        &created.identity,
        "correct-horse-vault-id-new",
    )
    .expect("change");
    assert_eq!(header_id(&changed), header_id(&created.bytes));
}

/// A body whose kept versions hold `VAULT_LIMIT` bytes: full entries, each with every earlier
/// version it keeps, so the JSON around the content is as large as it gets for this content.
fn body_at_the_vault_limit() -> Body {
    let entry = usize::try_from(ENTRY_LIMIT).expect("2 MB fits a usize");
    let entries = usize::try_from(VAULT_LIMIT).expect("20 MB fits a usize") / entry;
    let versions = EARLIER_VERSIONS + 1;
    let entries = (0..entries)
        .map(|n| Entry {
            path: format!("config/a-long-folder-name/secret-file-{n}.env"),
            versions: (0..versions)
                .map(|v| {
                    let len = entry / versions + usize::from(v < entry % versions);
                    Version {
                        hash: "f".repeat(64),
                        time: format!("2026-12-15T08:{v:02}:00.123456789Z"),
                        size: u64::try_from(len).expect("a version size fits a u64"),
                        content: vec![0xA5; len],
                    }
                })
                .collect(),
            ..Entry::default()
        })
        .collect();
    Body {
        entries,
        ..Body::default()
    }
}

#[test]
fn a_vault_at_its_size_limit_fits_the_largest_sealed_file() {
    let body = body_at_the_vault_limit();
    let content: usize = body
        .entries
        .iter()
        .flat_map(|e| &e.versions)
        .map(|v| v.content.len())
        .sum();
    assert_eq!(
        u64::try_from(content).expect("20 MB fits a u64"),
        VAULT_LIMIT
    );
    let bytes = format::create("correct-horse-vault-at-limit", &body)
        .expect("create")
        .bytes;
    let size = u64::try_from(bytes.len()).expect("a vault size fits a u64");
    assert!(size <= SEALED_VAULT_LIMIT, "{size} > {SEALED_VAULT_LIMIT}");
}
