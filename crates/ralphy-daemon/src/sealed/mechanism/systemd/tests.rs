use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::fake::{Fake, Installed};
use super::*;
use crate::sealed::first::{run, Host};
use crate::sealed::mechanism::Mechanism::{self, Machine, Systemd, SystemdTpm};
use crate::sealed::ProtectionLevel::{System, ThisMachine};
use crate::sealed::{
    ensure_store_key_with, open_sealed, protection_level, seal_owner_only, Secret, StoreKeyError,
};

const KEY: &[u8] = b"32 bytes that stand for the key.";
const ORDER: [Mechanism; 3] = [SystemdTpm, Systemd, Machine];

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
    let protected = Systemd.protect(KEY).unwrap();
    assert!(!has(&protected, KEY));
    // The fake gives the key back only when it read it from stdin.
    assert_eq!(Systemd.unprotect(&protected).unwrap().as_slice(), KEY);

    let said = std::fs::read(&record).unwrap();
    assert!(!has(&said, KEY), "the key is in an argument or a variable");
    let said = String::from_utf8(said).unwrap();
    let args: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("arg: "))
        .collect();
    let name = "arg: --name=ralphy-store-key";
    let expected = [
        "--user", name, "encrypt", "-", "-", "--user", name, "decrypt", "-", "-",
    ];
    let expected: Vec<String> = expected
        .iter()
        .map(|arg| arg.replace("arg: ", ""))
        .collect();
    let got: Vec<String> = args.iter().map(|arg| arg.replace("arg: ", "")).collect();
    assert_eq!(got, expected);
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let _fake = fake_at(fake_program(), &["--fake-hang"], Duration::from_millis(300));
    let started = Instant::now();
    let error = Systemd.protect(KEY).unwrap_err();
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
    for (tpm, word, level) in [
        ("no", "systemd-creds", ThisMachine),
        ("yes", "systemd-creds-tpm", System),
    ] {
        let _fake = fake(&[&format!("--fake-tpm={tpm}")]);
        let store = tempfile::tempdir().unwrap();
        assert_eq!(ensure_store_key_with(store.path(), &ORDER).unwrap(), level);
        let file = std::fs::read(store.path().join("store-key")).unwrap();
        let header = format!("RALPHY-STORE-KEY 1 {word}\n");
        assert!(file.starts_with(header.as_bytes()), "{tpm}");
        assert_eq!(protection_level(store.path()).unwrap(), Some(level));
    }
    assert_eq!(ThisMachine.words(), "Tied to this computer");
}

#[test]
fn a_tpm_is_read_from_the_first_line() {
    assert!(tpm_in(b"yes\n+firmware\n"));
    for said in [&b"no\n"[..], b"partial\n", b"", b"\nyes\n", b"yesterday\n"] {
        assert!(!tpm_in(said), "{said:?}");
    }
}

#[test]
fn a_weak_store_moves_up_to_systemd() {
    assert_eq!(Machine.stronger(&ORDER), Some(&ORDER[..2]));
    assert_eq!(Mechanism::OwnerOnly.stronger(&ORDER), Some(&ORDER[..]));
    assert_eq!(Systemd.stronger(&ORDER), None);
    assert_eq!(SystemdTpm.stronger(&ORDER), None);

    let _fake = fake(&[]);
    let store = store_with_a_token(&[]);
    let host = Host {
        mechanisms: &ORDER,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    let moved = run(store.path(), &host, &mut || {});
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
