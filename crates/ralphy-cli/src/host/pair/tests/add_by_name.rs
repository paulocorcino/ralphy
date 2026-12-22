//! A host saved at a private address: the add flow tests its name and stores
//! the first label of its machine name.

use super::*;
use crate::host::checks::CheckId;

const SAVED: &str = "paulo@192.168.1.20";

/// A Linux host whose SSH config adds nothing to [`SAVED`].
fn saved_host(probe: &str) -> FakeHost {
    let mut fake = linux_host(probe, &description("linux"));
    fake.resolved = Some(("192.168.1.20".to_owned(), 22));
    fake
}

/// The text of the local name check that `add` printed.
fn local_name_line(printed: Report<Vec<u8>>) -> String {
    let printed = String::from_utf8(printed.into_inner()).unwrap();
    printed
        .lines()
        .find(|l| l.contains("Local name:"))
        .unwrap_or_else(|| panic!("no local name check: {printed}"))
        .to_owned()
}

fn add_at_the_saved_address(fake: &mut FakeHost, store: &Path) -> Result<PeerDescriptor> {
    add(
        fake,
        &local(store),
        SAVED,
        None,
        None,
        no_keygen,
        |_| true,
        &as_the_host,
        &mut Report::text(Vec::new()),
    )
}

#[test]
fn add_tests_the_name_and_stores_its_first_label() {
    let store = tempfile::tempdir().unwrap();
    let mut fake = saved_host(LINUX_PROBE);
    fake.knock = Some(denied());
    let added = add_at_the_saved_address(&mut fake, store.path()).unwrap();
    let tunnel = added.tunnel.as_ref().unwrap();
    assert_eq!(tunnel.local_name.as_deref(), Some("svr"));
    let options = [
        "-o",
        "HostName=svr.local",
        "-o",
        "HostKeyAlias=192.168.1.20",
        "-o",
        "StrictHostKeyChecking=yes",
    ];
    assert_eq!(fake.knocks, [options]);
    let (stored, _) = peer::read_store(&peers_dir(store.path()));
    assert_eq!(stored, [added]);
}

#[test]
fn a_name_that_does_not_answer_is_a_note_and_the_add_goes_on() {
    let store = tempfile::tempdir().unwrap();
    let mut fake = saved_host(LINUX_PROBE);
    let unresolved = "ssh: Could not resolve hostname svr.local: Name or service not known\r\n";
    fake.knock = Some(out(255, "", unresolved));
    let mut printed = Report::text(Vec::new());
    add(
        &mut fake,
        &local(store.path()),
        SAVED,
        None,
        None,
        no_keygen,
        |_| true,
        &as_the_host,
        &mut printed,
    )
    .unwrap();
    let printed = String::from_utf8(printed.into_inner()).unwrap();
    assert!(
        printed.contains("[warn] Local name: this computer cannot reach svr.local"),
        "{printed}"
    );
    assert!(peers_dir(store.path()).exists());
}

#[test]
fn a_host_saved_by_name_gets_no_local_name_check() {
    let store = tempfile::tempdir().unwrap();
    let mut fake = linux_host(LINUX_PROBE, &description("linux"));
    let destination = Destination {
        dest: "paulo@svr.example.com",
        key_file: None,
        keygen: no_keygen,
    };
    let local = local(store.path());
    let checks = check(
        &mut fake,
        &local,
        destination,
        None,
        &mut Report::text(Vec::new()),
    );
    let checks = checks.unwrap();
    assert!(
        !checks.iter().any(|c| c.id == CheckId::LocalName),
        "{checks:?}"
    );
}

#[test]
fn a_port_from_the_ssh_config_stores_no_name_and_knocks_nowhere() {
    let store = tempfile::tempdir().unwrap();
    let mut fake = saved_host(LINUX_PROBE);
    fake.resolved = Some(("192.168.1.20".to_owned(), 2222));
    let mut printed = Report::text(Vec::new());
    let added = add(
        &mut fake,
        &local(store.path()),
        SAVED,
        None,
        None,
        no_keygen,
        |_| true,
        &as_the_host,
        &mut printed,
    )
    .unwrap();
    assert_eq!(added.tunnel.unwrap().local_name.as_deref(), Some(""));
    assert!(fake.knocks.is_empty(), "{:?}", fake.knocks);
    let line = local_name_line(printed);
    assert!(
        line.contains("[warn] Local name: the SSH config changes"),
        "{line}"
    );
}

#[test]
fn a_knock_that_cannot_start_is_a_note_and_the_add_goes_on() {
    let store = tempfile::tempdir().unwrap();
    let mut fake = saved_host(LINUX_PROBE);
    fake.knock_error = Some("starting ssh: the file was not found".to_owned());
    let mut printed = Report::text(Vec::new());
    let added = add(
        &mut fake,
        &local(store.path()),
        SAVED,
        None,
        None,
        no_keygen,
        |_| true,
        &as_the_host,
        &mut printed,
    )
    .unwrap();
    assert_eq!(added.tunnel.unwrap().local_name.as_deref(), Some("svr"));
    let line = local_name_line(printed);
    assert!(
        line.contains("[warn] Local name: could not test the name svr.local: starting ssh"),
        "{line}"
    );
}

#[test]
fn a_host_whose_name_cannot_be_read_stores_an_empty_name() {
    let store = tempfile::tempdir().unwrap();
    let probe = LINUX_PROBE.replace("--- host\nsvr.example.com\n", "");
    let mut fake = saved_host(&probe);
    let added = add_at_the_saved_address(&mut fake, store.path()).unwrap();
    assert_eq!(added.tunnel.unwrap().local_name.as_deref(), Some(""));
    assert!(fake.knocks.is_empty(), "{:?}", fake.knocks);
}
