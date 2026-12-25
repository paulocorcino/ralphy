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
        machine: Ok(()),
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
        (&["--fake-tpm=0"], "systemd-creds-tpm", System),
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

/// The start of a credential with a TPM, as systemd writes it: the kind, the sizes, an IV of
/// `iv` bytes filled to 8, then the PCR mask.
fn with_a_tpm(kind: u128, iv: u32, mask: u64) -> Vec<u8> {
    let sizes = [32, 16, iv, 16].map(u32::to_le_bytes).concat();
    let filled = usize::try_from(iv).unwrap().next_multiple_of(8);
    let iv = vec![0xff; filled];
    [&kind.to_be_bytes()[..], &sizes, &iv, &mask.to_le_bytes()].concat()
}

/// `bytes` as the program writes them: base64 in lines of 79 letters.
fn in_lines(bytes: &[u8]) -> Vec<u8> {
    let text = data_encoding::BASE64.encode(bytes);
    let lines: Vec<&[u8]> = text.as_bytes().chunks(79).collect();
    [&lines.join(&b'\n')[..], b"\n"].concat()
}

#[test]
fn a_credential_says_if_it_needs_a_tpm() {
    let of = |hex: &str| {
        let keys = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
        used_a_tpm(&in_lines(&[&keys[..], b"more bytes"].concat()))
    };
    assert!(of("ef4ac13679a9480ea7db68897f9f165d"));
    assert!(!of("55b9ed1d38594d43a8319d2ebb332ac6"), "the host alone");
    assert!(!of("058469daf6f54324800549da0f8ea2fb"), "no key");
    for other in [&b""[..], b"not base64", b"70rBNnmpSA6n22"] {
        assert!(!used_a_tpm(other), "{other:?}");
    }
}

/// PCR 7 is the Secure Boot state, which systemd 256 and 257 take when nobody names a PCR.
#[test]
fn a_credential_that_a_firmware_update_closes_is_refused() {
    // The kinds of `creds-util.h`: the host, the host with a TPM, and the same with a policy.
    const ALONE: u128 = 0x55b9_ed1d_3859_4d43_a831_9d2e_bb33_2ac6;
    const TPM: u128 = 0xef4a_c136_79a9_480e_a7db_6889_7f9f_165d;
    const SIGNED: u128 = 0xadbc_4ca3_efb6_4201_ba88_1b6f_2e40_95ea;
    let host = [&ALONE.to_be_bytes()[..], b"any bytes"].concat();
    assert_eq!(opens_later(&in_lines(&host)), Ok(()));
    // The size of the IV says where the mask is, also after the first line.
    for iv in [12, 16, 17, 64] {
        let of = |mask| opens_later(&in_lines(&with_a_tpm(TPM, iv, mask)));
        assert_eq!(of(0), Ok(()), "{iv}");
        for mask in [1, 1 << 7, 1 << 63] {
            let refused = of(mask).unwrap_err();
            assert!(
                refused.contains(&format!("PCR mask {mask:#x}")),
                "{refused}"
            );
        }
    }
    let signed = with_a_tpm(SIGNED, 12, 0);
    let refused = opens_later(&in_lines(&signed)).unwrap_err();
    assert!(refused.contains("a signed kernel image"), "{refused}");

    let whole = with_a_tpm(TPM, 12, 0);
    for end in 16..whole.len() {
        let refused = opens_later(&in_lines(&whole[..end])).unwrap_err();
        assert!(refused.contains("cannot be read"), "{end}: {refused}");
    }
    let no_end = [&whole[..24], &[0xff; 4], &whole[28..]].concat();
    assert!(opens_later(&in_lines(&no_end)).is_err());
    for other in [&[7; 64][..], b""] {
        let refused = opens_later(&in_lines(other)).unwrap_err();
        assert!(refused.contains("not known"), "{refused}");
    }
}

/// The next mechanism makes the store key then. One that is there opens all the same.
#[test]
fn a_store_key_is_not_made_with_a_tpm_that_measures_the_start() {
    let _fake = fake(&["--fake-tpm=128"]);
    let store = store_with_a_token(&[Systemd, Mechanism::Fake]);
    let file = std::fs::read(store.path().join("store-key")).unwrap();
    assert!(file.starts_with(b"RALPHY-STORE-KEY 1 fake\n"));
    let log = log_of_a_refusal(&[Systemd], None);
    assert!(log.contains("PCR mask 0x80"), "{log}");

    let made = ask("encrypt", KEY).unwrap();
    assert_eq!(SystemdTpm.unprotect(&made, ID).unwrap().as_slice(), KEY);
}

/// The credential needs the machine id too.
#[test]
fn a_machine_id_that_changes_makes_no_credential() {
    let _fake = Fake {
        program: fake_program(),
        modes: Vec::new(),
        limit: Duration::from_secs(60),
        machine: Err("its machine id can change".to_owned()),
    }
    .install();
    assert_eq!(
        Systemd.protect(KEY, ID),
        Err("its machine id can change".to_owned())
    );
    let made = ask("encrypt", KEY).unwrap();
    assert_eq!(Systemd.unprotect(&made, ID).unwrap().as_slice(), KEY);
}

/// The program of this system, when it has one: it needs systemd 256 or later.
#[cfg(target_os = "linux")]
#[test]
fn the_real_program_keeps_a_store_key_or_says_why_not() {
    let store = store_with_a_token(&[Systemd]);
    let level = protection_level(store.path()).unwrap().unwrap();
    match Systemd.protect(KEY, ID) {
        Ok(protected) => {
            let made = Systemd.that_made(&protected);
            println!("the real program works here: {}", made.word());
            assert!(!has(&protected, KEY));
            assert_eq!(made.unprotect(&protected, ID).unwrap().as_slice(), KEY);
            assert_eq!(level, made.level());
        }
        Err(reason) => {
            println!("the real program does not work here: {reason}");
            assert_ne!(reason.trim(), "");
            assert_eq!(level, crate::sealed::ProtectionLevel::OwnerOnly);
        }
    }
    // The next process has no key in memory.
    let copy = copy_of(store.path());
    let token = open_sealed(copy.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(token.unwrap().as_slice(), b"a token");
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
