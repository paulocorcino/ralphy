use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::fake::{Fake, Installed};
use super::*;
use crate::sealed::first::{run, Host};
use crate::sealed::mechanism::{
    self,
    Mechanism::{self, Machine, Systemd, SystemdTpm},
};
use crate::sealed::ProtectionLevel::{System, ThisMachine};
use crate::sealed::{
    ensure_store_key_with, keep_standing, open_sealed, protection_level, seal_owner_only,
    FirstSealing, Secret, StoreKeyError,
};

const KEY: &[u8] = b"32 bytes that stand for the key.";
/// The credential does not depend on it.
const ID: [u8; 8] = [1; 8];
const ORDER: [Mechanism; 2] = [Systemd, Machine];

/// The fake program, which is built in a folder above the test binary.
fn fake_program() -> PathBuf {
    let name = format!("creds_test_child{}", std::env::consts::EXE_SUFFIX);
    let tests = std::env::current_exe().unwrap();
    let found = tests.ancestors().skip(1).map(|folder| folder.join(&name));
    found
        .into_iter()
        .find(|path| path.is_file())
        .expect("the fake program is built")
}

fn fake_at(program: PathBuf, modes: &[&str], limit: Duration) -> Installed {
    let modes = modes.iter().map(|mode| (*mode).to_owned()).collect();
    Fake {
        program,
        modes,
        limit,
    }
    .install()
}

fn fake(modes: &[&str]) -> Installed {
    fake_at(fake_program(), modes, Duration::from_secs(60))
}

fn has(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|at| at == part)
}

#[test]
fn the_store_key_travels_only_on_stdin() {
    let folder = tempfile::tempdir().unwrap();
    let record = folder.path().join("record");
    let _fake = fake(&[&format!("--fake-record={}", record.display())]);
    let protected = Systemd.protect(KEY, ID).unwrap();
    assert!(!has(&protected, KEY));
    // The fake gives the key back only when it read it from stdin.
    assert_eq!(Systemd.unprotect(&protected, ID).unwrap().as_slice(), KEY);

    // Each argument, and nothing that holds what stdin gave. The order is the one that was
    // measured with the real program.
    let said = std::fs::read_to_string(&record).unwrap();
    let asked = |verb| format!("arg: {verb}\narg: --user\narg: {NAME}\narg: -\narg: -\n");
    assert_eq!(said, asked("encrypt") + &asked("decrypt"));
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let _fake = fake_at(fake_program(), &["--fake-hang"], Duration::from_millis(300));
    let started = Instant::now();
    let error = Systemd.protect(KEY, ID).unwrap_err();
    assert!(error.ends_with("did not end in time"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(30));

    // An input that no program reads does not hold the caller either.
    let (command, limit) = program().unwrap();
    let input = vec![7u8; 4 << 20];
    let error = child::run(command, Some(&input), limit, CAP).unwrap_err();
    assert!(error.ends_with("did not end in time"), "{error}");
    assert_eq!((LIMIT, CAP), (Duration::from_secs(10), 64 * 1024));
}

fn store_with_a_token(mechanisms: &[Mechanism]) -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    ensure_store_key_with(store.path(), mechanisms).unwrap();
    seal_owner_only(store.path(), &Secret::DaemonToken, b"a token").unwrap();
    store
}

/// What a process with no key in memory finds: the files of the store, in a new folder.
fn copy_of(store: &Path) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    for name in ["store-key", "daemon-token"] {
        std::fs::copy(store.join(name), copy.path().join(name)).unwrap();
    }
    copy
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.retain(|name| name != "sealed.lock");
    names.sort();
    names
}

#[test]
fn a_missing_program_is_never_a_lower_level() {
    let store = {
        let _fake = fake(&[]);
        store_with_a_token(&[Systemd])
    };
    let gone = store.path().join("no-such-program");
    for (program, modes, reason) in [
        (gone, vec![], "systemd-creds is not on this system"),
        (
            fake_program(),
            vec!["--fake-fail=Bad credential format"],
            "Bad credential format",
        ),
    ] {
        let copy = copy_of(store.path());
        let (names, key) = (
            names_in(copy.path()),
            std::fs::read(copy.path().join("store-key")),
        );
        let _fake = fake_at(program, &modes, Duration::from_secs(60));
        let made = ensure_store_key_with(copy.path(), &[Systemd, Mechanism::OwnerOnly]);
        let Err(StoreKeyError::Mechanism(said)) = made else {
            panic!("the store key opened or was made again: {made:?}");
        };
        assert!(said.contains(reason), "{said}");
        let secret = open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
        assert!(secret.to_string().contains(reason), "{secret}");
        // Nothing was made in its place, and the file did not change.
        assert_eq!(names_in(copy.path()), names);
        assert_eq!(
            std::fs::read(copy.path().join("store-key")).unwrap(),
            key.unwrap()
        );
    }
}

#[test]
fn systemd_without_a_tpm_is_tied_to_the_machine() {
    for (modes, word, level) in [
        (&[][..], "systemd-creds", ThisMachine),
        (&["--fake-tpm"], "systemd-creds-tpm", System),
    ] {
        let _fake = fake(modes);
        let store = tempfile::tempdir().unwrap();
        assert_eq!(ensure_store_key_with(store.path(), &ORDER).unwrap(), level);
        let file = std::fs::read(store.path().join("store-key")).unwrap();
        let header = format!("RALPHY-STORE-KEY 1 {word}\n");
        assert!(file.starts_with(header.as_bytes()), "{word}");
        assert_eq!(protection_level(store.path()).unwrap(), Some(level));
    }
    assert_eq!(ThisMachine.words(), "Tied to this computer");
}

#[test]
fn a_credential_says_if_it_needs_a_tpm() {
    // The start of the base64 of each kind of `creds-util.h`, then other bytes.
    let of = |hex: &str| {
        let keys = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
        let text = data_encoding::BASE64.encode(&[&keys[..], b"more bytes"].concat());
        used_a_tpm(text.as_bytes())
    };
    assert!(of("ef4ac13679a9480ea7db68897f9f165d"));
    assert!(of("adbc4ca3efb64201ba881b6f2e4095ea"));
    assert!(!of("55b9ed1d38594d43a8319d2ebb332ac6"), "the host alone");
    assert!(!of("058469daf6f54324800549da0f8ea2fb"), "no key");
    for other in [
        &b""[..],
        b"not base64, and longer than 24",
        b"70rBNnmpSA6n22",
    ] {
        assert!(!used_a_tpm(other), "{other:?}");
    }
}

/// Each secret waits for the store key: a program that hangs is not asked once for each.
#[test]
fn a_store_key_that_does_not_open_is_asked_once_in_a_start() {
    let store = {
        let _fake = fake(&[]);
        store_with_a_token(&[Systemd])
    };
    let copy = copy_of(store.path());
    let record = copy.path().join("record");
    let _fake = fake(&[
        &format!("--fake-record={}", record.display()),
        "--fake-fail=no TPM answers",
    ]);
    let first = start(copy.path());
    assert!(matches!(first.level, Err(StoreKeyError::Mechanism(_))));
    keep_standing(copy.path(), &first);
    let error = open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
    assert!(error.to_string().contains("no TPM answers"), "{error}");
    let asked = std::fs::read_to_string(&record).unwrap();
    assert_eq!(asked.matches("arg: decrypt").count(), 1, "{asked}");
}

fn start(store: &Path) -> FirstSealing {
    let host = Host {
        mechanisms: &ORDER,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    run(store, &host, &mut || {})
}

#[test]
fn a_weak_store_moves_up_to_systemd() {
    assert_eq!(Machine.stronger(&ORDER), Some(&ORDER[..1]));
    assert_eq!(Mechanism::OwnerOnly.stronger(&ORDER), Some(&ORDER[..]));
    assert_eq!(Systemd.stronger(&ORDER), None);
    assert_eq!(SystemdTpm.stronger(&ORDER), None);

    let _fake = fake(&[]);
    let store = store_with_a_token(&[]);
    let moved = start(store.path());
    assert_eq!(moved.level.unwrap(), ThisMachine);
    assert!(moved.undone.is_empty(), "{:?}", moved.undone);
    let file = std::fs::read(store.path().join("store-key")).unwrap();
    assert!(file.starts_with(b"RALPHY-STORE-KEY 1 systemd-creds\n"));
    let token = open_sealed(store.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(token.unwrap().as_slice(), b"a token");
}

#[test]
fn the_reason_of_a_program_is_one_line_of_words() {
    assert_eq!(
        child::words_of(b"\n  Bad credential format\x1b[0m\nmore\n"),
        "Bad credential format[0m"
    );
    assert_eq!(child::words_of(b""), "");
    assert_eq!(child::words_of(&[b'a'; 1000]).len(), 200);
}

/// What the log says when no way of `mechanisms` works, with `in_use` as the way until then.
fn log_of_a_refusal(mechanisms: &[Mechanism], in_use: Option<Mechanism>) -> String {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("log");
    let file = std::fs::File::create(&path).unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || file.try_clone().unwrap())
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::callsite::rebuild_interest_cache();
        let found = mechanism::protect_with_first(mechanisms, in_use, KEY, ID);
        assert!(found.is_none());
    });
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn one_start_says_once_what_does_not_work() {
    let _fake = fake(&["--fake-fail=unrecognized option '--user'"]);
    let ways = [Systemd, Mechanism::Unopenable];
    for (in_use, level) in [
        (None, "WARN"),
        (Some(Mechanism::OwnerOnly), "WARN"),
        // The store key is protected: a stronger way that is not here is no alarm.
        (Some(Machine), "INFO"),
    ] {
        let log = log_of_a_refusal(&ways, in_use);
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains(level), "{log}");
        assert!(log.contains("unrecognized option"), "{log}");
        assert!(log.contains("unopenable: it never opens"), "{log}");
    }
}
