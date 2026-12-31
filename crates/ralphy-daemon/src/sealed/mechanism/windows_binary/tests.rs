use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::fake::{Scene, NAMED};
use super::*;
use crate::sealed::first::{self, Host as SealingHost};
use crate::sealed::mechanism::{
    bound, order_on, systemd,
    Mechanism::{self, Fake, Machine, OwnerOnly, Systemd, SystemdTpm, WindowsAccount},
};
use crate::sealed::ProtectionLevel::{self, System};
use crate::sealed::{
    ensure_store_key_with, first::FirstSealing, open_again, open_sealed, seal_owner_only,
    waits_for_windows, Secret, StoreKeyError,
};

const KEY: &[u8] = b"32 bytes that stand for the key.";

/// A store with a token, whose key `mechanisms` protect.
fn seal_with(store: &Path, mechanisms: &[Mechanism], header: &str) {
    ensure_store_key_with(store, mechanisms).unwrap();
    assert_eq!(header_of(store), header);
    seal_owner_only(store, &Secret::DaemonToken, b"a token").unwrap();
}

/// The word in the store key file that names the mechanism.
fn header_of(store: &Path) -> String {
    let file = std::fs::read(store.join("store-key")).unwrap();
    let line = file.split(|byte| *byte == b'\n').next().unwrap();
    let word = line.strip_prefix(b"RALPHY-STORE-KEY 1 ").unwrap();
    String::from_utf8(word.to_vec()).unwrap()
}

fn start(store: &Path, mechanisms: &[Mechanism]) -> FirstSealing {
    start_with(store, mechanisms, &mut || {})
}

fn start_with(store: &Path, mechanisms: &[Mechanism], reached: &mut dyn FnMut()) -> FirstSealing {
    let host = SealingHost {
        mechanisms,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    first::run(store, &host, reached)
}

fn token_in(store: &Path) -> Vec<u8> {
    let token = open_sealed(store, &Secret::DaemonToken).unwrap();
    token.expect("a token").to_vec()
}

#[test]
fn no_path_file_keeps_the_machine_binding() {
    let scene = Scene::new();
    let store = scene.store();
    let without = [Systemd, Machine];
    // The daemon was started with the folder, and no Ralphy on Windows wrote its path there.
    std::fs::create_dir_all(scene.windows_store().join("peers")).unwrap();
    scene.keep();
    assert_eq!(order_on("linux", &store), without);
    assert!(!store.join(FOLDER_FILE).exists());

    let _computer = bound::fake::install();
    ensure_store_key_with(&store, &[Machine]).unwrap();
    assert_eq!(header_of(&store), "machine");
    let key = std::fs::read(store.join("store-key")).unwrap();
    // The Windows account is asked, and has no binary.
    let made = start(&store, &[WindowsAccount, Machine]);
    assert_eq!(made.level.unwrap(), ProtectionLevel::ThisMachine);
    assert_eq!(std::fs::read(store.join("store-key")).unwrap(), key);

    // A computer with Linux alone can hold the disk of a Windows with Ralphy.
    scene.windows_starts(NAMED);
    scene.keep();
    assert_ne!(order_on("linux", &store), without);
    let not_wsl = Host {
        is_wsl: false,
        ..Host::this()
    };
    let _host = fake::install(not_wsl);
    assert_eq!(order_on("linux", &store), without);
    std::fs::remove_file(store.join(FOLDER_FILE)).unwrap();
    scene.keep();
    assert!(!store.join(FOLDER_FILE).exists());
}

/// Each weaker way of a store in WSL, with its word in the header.
const WEAKER: [(&[Mechanism], &str); 3] = [
    (&[], "owner-only"),
    (&[Machine], "machine"),
    (&[Systemd], "systemd-creds"),
];

/// Also after a stop at each step, with a Windows binary that does not work at the next start.
#[test]
fn a_wsl_store_moves_up_to_the_windows_account() {
    let (_computer, _systemd) = (bound::fake::install(), systemd::fake::install());
    for (weaker, header) in WEAKER {
        let mut stops = 0;
        while stopped_and_finished(weaker, header, stops) {
            stops += 1;
        }
        // The look at the store key, the new key, the token and the last rename. The token waits
        // for its replacement already, so the record does not change.
        assert_eq!(stops, 4, "{header}");
    }
    let order = &[WindowsAccount, Systemd, Machine];
    assert_eq!(Machine.stronger(order), Some(&order[..2]));
    assert_eq!(Systemd.stronger(order), Some(&order[..1]));
    // These two have the level of the system already.
    assert_eq!(SystemdTpm.stronger(order), None);
    assert_eq!(WindowsAccount.stronger(order), None);
}

/// Moves a store up from `weaker`, stops after `stops` writes, and ends the move at a later
/// start. Returns whether the move was cut.
fn stopped_and_finished(weaker: &[Mechanism], header: &str, stops: usize) -> bool {
    let when = format!("from {header}, a stop after write {stops}");
    let scene = Scene::new();
    let store = scene.store();
    seal_with(&store, weaker, header);
    // The first sealing is over: only the move is left to stop.
    assert!(start(&store, &[]).undone.is_empty());
    scene.windows_starts(NAMED);
    scene.keep();
    let order = order_on("linux", &store);
    assert_eq!(order, [WindowsAccount, Systemd, Machine]);
    let mut left = stops;
    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        start_with(&store, order, &mut || {
            if left == 0 {
                std::panic::resume_unwind(Box::new("stopped"));
            }
            left -= 1;
        })
    }))
    .is_err();
    let found = scene.in_a_new_process();
    assert_eq!(token_in(found.path()), b"a token", "{when}");

    // This start changes what it can, and loses nothing. Its next mechanisms are not asked.
    scene.set_mode("old");
    let without = scene.copy_of(&store);
    drop(start(without.path(), &[WindowsAccount]));
    scene.set_mode("");

    let next = scene.copy_of(without.path());
    let moved = start(next.path(), order);
    assert!(moved.undone.is_empty(), "{when}: {:?}", moved.undone);
    assert_eq!(moved.level.unwrap(), System, "{when}");
    assert_eq!(header_of(next.path()), "windows-account", "{when}");
    assert!(!next.path().join("store-key.next").exists(), "{when}");
    assert_eq!(token_in(next.path()), b"a token", "{when}");
    cut
}

/// The sealing makes the key, so the folder is kept before it. Only the first folder counts.
#[test]
fn a_start_keeps_the_folder_of_the_first_peer_store() {
    let scene = Scene::new();
    let other = scene.root.path().join("other");
    scene.windows_starts(NAMED);
    write_path_file(&other, Path::new(NAMED)).unwrap();
    crate::serve::prepare_store(&scene.store(), &[], &[scene.windows_store(), other]);
    let kept = read_line(&scene.store().join(FOLDER_FILE)).unwrap();
    assert_eq!(Path::new(&kept), scene.windows_store().join("peers"));
    assert!(scene.store().join("store-key").is_file());
}

/// The kernels of WSL 2 and of WSL 1, then the one of Ubuntu.
#[test]
fn wsl_is_known_by_its_kernel() {
    assert!(is_wsl_kernel("6.18.58.1-microsoft-standard-WSL2\n"));
    assert!(is_wsl_kernel("4.4.0-26100-Microsoft\n"));
    assert!(!is_wsl_kernel("6.8.0-51-generic\n"));
}

/// The CLI in WSL has no `--peer-store`, and the binary can move between two starts.
#[test]
fn each_process_finds_the_binary_by_itself() {
    let scene = Scene::sealed();
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");

    // Windows has Ralphy at another place, and the path file says so.
    scene.put_binary("Other");
    std::fs::remove_dir_all(scene.folder("Ralphy bin")).unwrap();
    scene.windows_starts(r"\\?\c:\Other\ralphy.exe");
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");

    // The Windows store moved, and a start of the daemon names the new folder.
    let kept = std::fs::read(scene.store().join(FOLDER_FILE)).unwrap();
    std::fs::remove_dir_all(scene.windows_store()).unwrap();
    scene.keep();
    assert_eq!(
        std::fs::read(scene.store().join(FOLDER_FILE)).unwrap(),
        kept
    );
    let moved = scene.root.path().join("moved");
    write_path_file(&moved, Path::new(r"C:\Other\ralphy.exe")).unwrap();
    keep_folder(&scene.store(), &moved).unwrap();
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");
}

#[test]
fn a_missing_windows_binary_is_named() {
    let scene = Scene::sealed();
    let binary = scene.folder("Ralphy bin").join("ralphy.exe");
    let path_file = scene.windows_store().join("peers").join(PATH_FILE);
    let fails = |case: &str, reason: &str| {
        let copy = scene.in_a_new_process();
        let key = std::fs::read(copy.path().join("store-key")).unwrap();
        // The next mechanism works, and is not asked.
        let made = ensure_store_key_with(copy.path(), &[WindowsAccount, Fake, OwnerOnly]);
        let Err(StoreKeyError::WindowsAccount(why)) = made else {
            panic!("the store key opened or was made again: {made:?}");
        };
        let said = why.to_string();
        assert!(said.starts_with(case), "{said}");
        assert!(said.contains(reason), "{said}");
        let secret = open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
        let advice = secret.advice();
        assert!(advice.contains(&said), "{advice}");
        let first = if case == "Ralphy on Windows refused: " {
            "First start the Ralphy daemon on Windows once, or update Ralphy on Windows"
        } else {
            "First wait some minutes: a running daemon tries again by itself"
        };
        assert!(advice.contains(first), "{advice}");
        assert!(!advice.to_lowercase().contains("delete"), "{advice}");
        assert_eq!(std::fs::read(copy.path().join("store-key")).unwrap(), key);
    };
    let refused = "Ralphy on Windows refused: ";
    let no_answer = "Ralphy on Windows gave no answer that this Ralphy knows: ";
    let not_started = "Ralphy on Windows did not start: ";
    for (mode, case, reason) in [
        ("old", no_answer, "error: unrecognized subcommand"),
        ("fail", no_answer, "ralphy.exe failed: exit "),
        ("refuse nothing", no_answer, "words that this Ralphy does"),
        ("refuse other-account", refused, "another Windows account"),
        ("refuse version", refused, "does not know the version"),
    ] {
        scene.set_mode(mode);
        fails(case, reason);
    }
    std::fs::remove_file(&binary).unwrap();
    fails(not_started, "it is not at ");
    // As with a WSL that starts no Windows program: the file is there.
    std::fs::write(&binary, "not a program").unwrap();
    fails(not_started, "starting ");
    std::fs::remove_file(path_file).unwrap();
    fails(not_started, "windows-binary cannot be read");
    std::fs::write(scene.store().join(FOLDER_FILE), "").unwrap();
    fails(
        not_started,
        "this store does not say where Ralphy on Windows is",
    );
}

/// A systemd service has no `WSL_INTEROP`, and the socket it uses then can be dead (#1639).
#[test]
fn a_key_opens_through_another_socket_of_wsl() {
    let scene = Scene::sealed();
    let protected = protect(&scene.store(), KEY).unwrap();
    scene.asked();
    let open = || unprotect(&scene.store(), &protected);
    scene.set_mode("only live");
    assert_eq!(open().unwrap().as_slice(), KEY);
    assert_eq!(
        scene.asked(),
        3,
        "its own socket, the dead one, the live one"
    );
    scene.set_mode("only no-socket");
    let Err(NoAnswer(why)) = open() else {
        panic!("a dead socket answered");
    };
    assert!(why.contains("accept4 failed 110"), "{why}");
    assert_eq!(scene.asked(), 3);
    scene.set_mode("refuse other-account");
    assert!(matches!(open(), Err(Refused(_))));
    assert_eq!(scene.asked(), 1, "a refusal is an answer");
    // A new key has another way, so its start does not wait.
    scene.set_mode("only live");
    assert!(protect(&scene.store(), KEY).is_err());
    assert_eq!(scene.asked(), 1);
}

#[test]
fn the_sockets_share_one_time_limit() {
    let scene = Scene::with_limits(Duration::from_secs(60), Duration::from_millis(1500));
    scene.windows_starts(NAMED);
    scene.keep();
    scene.set_mode("hang");
    let started = Instant::now();
    unprotect(&scene.store(), KEY).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(3), "one limit each");
    assert_eq!(scene.asked(), 3);
    let minute = Duration::from_secs(60);
    let until = Instant::now() + minute;
    assert!(share(until, 1) <= minute / 2);
    assert!(share(until, 0) > minute / 2);
    assert_eq!(share(Instant::now(), 0), Duration::ZERO);
}

#[test]
fn a_key_that_got_no_answer_is_asked_again() {
    let scene = Scene::sealed();
    let copy = scene.in_a_new_process();
    let token = || open_sealed(copy.path(), &Secret::DaemonToken);
    assert!(open_again(copy.path()), "nothing waits");
    scene.set_mode("fail");
    token().unwrap_err();
    assert!(waits_for_windows(copy.path()));
    assert!(!open_again(copy.path()));
    scene.set_mode("");
    token().expect_err("a read does not ask again");
    assert!(open_again(copy.path()));
    assert!(!waits_for_windows(copy.path()));
    assert_eq!(token().unwrap().expect("a token").as_slice(), b"a token");

    let refused = scene.in_a_new_process();
    scene.set_mode("fail");
    open_sealed(refused.path(), &Secret::DaemonToken).unwrap_err();
    scene.set_mode("refuse other-account");
    assert!(open_again(refused.path()), "a refusal ends the wait");
    scene.asked();
    assert!(open_again(refused.path()));
    assert_eq!(scene.asked(), 0);
}

#[test]
fn a_read_does_not_wait_while_windows_is_asked_again() {
    let scene = Scene::sealed();
    let copy = scene.in_a_new_process();
    scene.set_mode("fail");
    open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
    scene.asked();
    let _short = fake::install(Host {
        to_open: Duration::from_secs(3),
        ..Host::this()
    });
    scene.set_mode("hang");
    let asked = scene.folder("Ralphy bin").join("fake-asked");
    let store = copy.path().to_owned();
    let reader = std::thread::spawn(move || {
        while !asked.exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        open_sealed(&store, &Secret::DaemonToken).unwrap_err();
    });
    assert!(!open_again(copy.path()));
    assert!(reader.is_finished(), "the read waited for Windows");
    reader.join().unwrap();
}

/// The limit to open a key is not the one to make it: here the other one is a minute.
#[test]
fn a_windows_binary_that_hangs_is_stopped() {
    let (short, long) = (Duration::from_millis(300), Duration::from_secs(60));
    let started = Instant::now();
    let hangs = |to_make, to_open| {
        let scene = Scene::with_limits(to_make, to_open);
        scene.windows_starts(NAMED);
        scene.keep();
        scene.set_mode("hang");
        scene
    };
    let is_stopped = |asked: Answered| {
        let Err(NoAnswer(why)) = asked else {
            panic!("{:?}", asked.map(drop));
        };
        assert!(why.ends_with("did not end in time"), "{why}");
    };
    {
        let scene = hangs(long, short);
        is_stopped(unprotect(&scene.store(), KEY));
    }
    let scene = hangs(short, long);
    is_stopped(protect(&scene.store(), KEY));
    // A store with another way is made without the Windows account.
    let level = ensure_store_key_with(&scene.store(), &[WindowsAccount, OwnerOnly]).unwrap();
    assert_eq!(level, ProtectionLevel::OwnerOnly);
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(TO_OPEN > TO_MAKE);
}

#[test]
fn only_a_file_on_a_windows_drive_has_a_path_in_wsl() {
    let path = |named| path_in_wsl(Path::new("/mnt"), named);
    let expected = PathBuf::from("/mnt/c/Users/a b/ralphy.exe");
    assert_eq!(path(r"C:\Users\a b\ralphy.exe"), Some(expected.clone()));
    assert_eq!(path(r"\\?\C:\Users\a b\ralphy.exe"), Some(expected));
    let dots = PathBuf::from("/mnt/c/a..b/.bin/ralphy.exe");
    assert_eq!(path(r"C:\a..b\.bin\ralphy.exe"), Some(dots));
    for other in [
        "",
        r"C:\",
        "ralphy.exe",
        r"C:ralphy.exe",
        "/usr/bin/ralphy",
        r"\\server\share\ralphy.exe",
        r"\\?\UNC\server\share\ralphy.exe",
        r"CC:\ralphy.exe",
        r"C:\..\..\home\x\prog",
        r"C:\a/../../x\prog",
        r"C:\.\ralphy.exe",
        r"C:\Users\..",
    ] {
        assert_eq!(path(other), None, "{other}");
    }
}

/// The real binary answers the same on every system, and only Windows does the work.
#[test]
fn the_binary_side_protects_for_wsl_only() {
    let asked = |verb, bytes: &[u8]| {
        let mut said = Vec::new();
        let question = protocol::question(verb, bytes);
        let done = answer_one(question.as_slice(), &mut said).unwrap();
        let read = protocol::read_answer(&said).map_err(|why| why.to_string());
        assert_eq!(done, read.is_ok());
        read
    };
    if cfg!(not(windows)) {
        let refused = protocol::Refusal::System.to_string();
        assert_eq!(asked(Verb::Protect, KEY), Err(refused));
        return;
    }
    let protected = asked(Verb::Protect, KEY).unwrap();
    assert!(!protected.windows(KEY.len()).any(|part| part == KEY));
    assert_eq!(asked(Verb::Open, &protected).unwrap().as_slice(), KEY);
    // The key of a Windows store is another use of the same account.
    let damaged = protocol::Refusal::Damaged.to_string();
    let of_windows = dpapi::protect(KEY).unwrap();
    assert_eq!(asked(Verb::Open, &of_windows), Err(damaged.clone()));
    assert!(asked(Verb::Open, b"not protected").is_err());
    assert_eq!(dpapi::unprotect(&protected), Err(damaged));
}
