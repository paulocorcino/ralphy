use super::*;

fn first(store: &Path) -> Guard {
    match acquire(store).expect("a temp store accepts the lock") {
        Acquired::First(guard) => guard,
        Acquired::Second => panic!("no other tray holds the lock of a new store"),
    }
}

#[test]
fn a_second_tray_asks_the_first_to_open_the_window() {
    let store = tempfile::tempdir().expect("temp dir");
    let guard = first(store.path());
    let second = acquire(store.path()).expect("a second acquire answers");
    assert!(matches!(second, Acquired::Second), "{second:?}");
    assert!(store.path().join("tray-open-request").is_file());
    assert!(guard.take_open_request().expect("the request is readable"));
    assert!(!guard.take_open_request().expect("no request is readable"));
}

#[test]
fn an_exit_request_reaches_the_running_tray_and_not_the_next_one() {
    let store = tempfile::tempdir().expect("temp dir");
    let guard = first(store.path());
    request_exit(store.path()).expect("the request is written");
    assert!(guard.take_exit_request().expect("the request is readable"));
    request_exit(store.path()).expect("a request nobody reads");
    drop(guard);
    let next = first(store.path());
    assert!(!next.take_exit_request().expect("no request is readable"));
}

#[test]
fn the_lock_goes_with_the_tray() {
    let store = tempfile::tempdir().expect("temp dir");
    let held = || is_held(store.path()).expect("the lock is readable");
    assert!(!held(), "no tray ever ran");
    let guard = first(store.path());
    assert!(held());
    drop(guard);
    assert!(!held());
    let again = acquire(store.path()).expect("acquire answers");
    assert!(matches!(again, Acquired::First(_)), "{again:?}");
}
