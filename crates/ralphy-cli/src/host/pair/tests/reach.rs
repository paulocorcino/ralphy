//! A paired host whose saved address no longer reaches it.

use super::remove::paired_by_name;
use super::*;

/// `host check` and `host install` connect here, as the daemon does for its tunnel.
#[test]
fn a_paired_host_is_reached_by_its_local_name() {
    let (store, host) = paired_by_name();
    let dest = host.tunnel.as_ref().expect("a tunnel").destination.as_str();
    let mut fake = FakeHost::default()
        .answer("uname -s", out(255, "", "Connection timed out"))
        .answer("uname -s", out(0, "Linux\n", ""));
    let by_name = saved_by_name(store.path(), dest);
    let destination = Destination {
        dest,
        key_file: None,
        keygen: no_keygen,
    };
    let printed = &mut Report::text(Vec::new());
    let (_, os) = connect(&mut fake, store.path(), (destination, by_name), printed).unwrap();
    assert_eq!(os, HostOs::Linux);
    assert!(fake.current.contains(&"HostName=svr.local".to_owned()));
    assert_eq!(saved_by_name(store.path(), "me@another"), None);

    // A host that was added before its local name was saved has the name of the host.
    let mut older = host.clone();
    older.tunnel.as_mut().expect("a tunnel").local_name = None;
    peer::write_descriptor(store.path(), &older).expect("saved");
    let options = saved_by_name(store.path(), dest).expect("a name");
    assert!(options.contains(&format!("HostName={}.local", older.name)));
}
