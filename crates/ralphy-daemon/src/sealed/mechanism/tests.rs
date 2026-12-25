use std::path::Path;

use super::*;

/// The order of each system. A store of a test is in a temporary folder, so it makes no item in
/// the keychain of the person, and starts no service of the system.
#[test]
fn a_store_in_a_temporary_folder_asks_no_service_of_the_system() {
    let temporary = tempfile::tempdir().unwrap();
    let lasting = Path::new(env!("CARGO_MANIFEST_DIR"));
    for store in [temporary.path(), lasting] {
        assert_eq!(order_on("windows", store), [Mechanism::Dpapi]);
        assert_eq!(order_on("freebsd", store), []);
    }
    let linux = [Mechanism::Systemd, Mechanism::Machine];
    assert_eq!(order_on("linux", lasting), linux);
    assert_eq!(order_on("linux", temporary.path()), [Mechanism::Machine]);
    assert_eq!(order_on("macos", lasting), [Mechanism::Keychain]);
    assert_eq!(order_on("macos", temporary.path()), []);
}
