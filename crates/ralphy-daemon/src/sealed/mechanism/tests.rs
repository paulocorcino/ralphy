use std::path::Path;

use super::*;

/// What `run` writes to the log.
pub(super) fn log_of(run: impl FnOnce()) -> String {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("log");
    let file = std::fs::File::create(&path).unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || file.try_clone().unwrap())
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::callsite::rebuild_interest_cache();
        run();
    });
    std::fs::read_to_string(path).unwrap()
}

/// The order of each system. A store of a test is in a temporary folder, so it starts no
/// service of the system, unless the test puts the home folder there too.
#[test]
fn a_store_in_a_temporary_folder_asks_no_service_of_the_system() {
    let temporary = tempfile::tempdir().unwrap();
    let lasting = Path::new(env!("CARGO_MANIFEST_DIR"));
    for store in [temporary.path(), lasting] {
        assert_eq!(order_on("macos", store), [Mechanism::Machine]);
        assert_eq!(order_on("windows", store), [Mechanism::Dpapi]);
        assert_eq!(order_on("freebsd", store), []);
    }
    let here = order_on(std::env::consts::OS, lasting);
    assert_eq!(order_for(lasting), here);
    let linux = [Mechanism::Systemd, Mechanism::Machine];
    let log = log_of(|| assert_eq!(order_on("linux", lasting), linux));
    assert_eq!(log, "");
    let log = log_of(|| assert_eq!(order_on("linux", temporary.path()), [Mechanism::Machine]));
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains("INFO"), "{log}");
    assert!(log.contains("a folder for temporary files"), "{log}");
}
