use super::linux::{id_stays, is_live, uid_in};
use super::*;

const KEY: &[u8] = b"32 bytes that stand for the key.";
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef\n";
const ROOT_UUID: &str = "c0a86400-0000-4000-8000-000000000001\n";

fn machine() -> Machine {
    Machine::new(MACHINE_ID, ROOT_UUID, 1000).unwrap()
}

#[test]
fn the_binding_needs_the_same_machine() {
    let protected = machine().protect(KEY).unwrap();
    assert!(!protected.windows(KEY.len()).any(|part| part == KEY));
    assert_eq!(machine().unprotect(&protected).unwrap().as_slice(), KEY);

    let mut others = [machine(), machine(), machine()];
    others[0].id = MACHINE_ID.trim().replacen('0', "1", 1);
    others[1].root_uuid = ROOT_UUID.trim().replacen('c', "d", 1);
    others[2].uid = 1001;
    for other in others {
        let error = other.unprotect(&protected).expect_err("it opened");
        assert!(error.starts_with("it was made on another"), "{error}");
    }

    for at in 0..protected.len() {
        let mut changed = protected.to_vec();
        changed[at] ^= 1;
        assert!(machine().unprotect(&changed).is_err(), "byte {at}");
        assert!(machine().unprotect(&protected[..at]).is_err(), "cut {at}");
    }
}

/// The key of every bound store on disk is made so. The expected bytes come from an HKDF-SHA256
/// written with the `hmac` module of Python, over the three values with their lengths.
#[test]
fn the_made_key_never_changes() {
    let key = machine().key(&[7; SALT_LEN]).unwrap();
    let expected = "b45be88556238484aaf58e0b8f8bb127089f59df36bb47654c147df9932f8e4f";
    assert_eq!(data_encoding::HEXLOWER.encode(key.as_slice()), expected);
}

#[test]
fn a_machine_with_no_identity_is_refused() {
    let no_id = "this system has no machine id in /etc/machine-id";
    let short = "123456789abcdef0123456789abcdef\n";
    let long = format!("0{MACHINE_ID}");
    let not_hex = MACHINE_ID.replace('f', "g");
    for id in ["", "\n", "uninitialized\n", short, &long, &not_hex] {
        assert_eq!(Machine::new(id, ROOT_UUID, 1000).unwrap_err(), no_id);
    }
    let two = format!("{ROOT_UUID}{ROOT_UUID}");
    for uuid in ["", "\n", "overlay\n", &two] {
        let refused = Machine::new(MACHINE_ID, uuid, 1000).unwrap_err();
        assert_eq!(refused, "the root file system has no UUID", "{uuid:?}");
    }
}

#[test]
fn the_uid_is_the_real_one() {
    let status = "Name:\tralphy\nUid:\t1000\t0\t0\t0\nGid:\t100\t100\t100\t100\n";
    assert_eq!(uid_in(status), Some(1000));
    assert_eq!(uid_in("Name:\tUid:\nGid:\t100\n"), None);
}

/// The lines of `/proc/self/mountinfo` of Ubuntu 22.04 in WSL, and what systemd, a container and
/// a system with `/etc` in memory add.
#[test]
fn a_machine_id_that_can_change_is_refused() {
    const ROOT: &str = "64 47 8:48 / / rw,relatime - ext4 /dev/sdd rw,data=ordered";
    const RUN: &str = "75 64 0:47 / /run rw,nosuid,nodev shared:6 - tmpfs none rw,mode=755";
    const OVER: &str = "90 64 0:47 /machine-id /etc/machine-id ro shared:6 - tmpfs tmpfs rw";
    const BOUND: &str = "91 64 8:48 /ids/a /etc/machine-id rw,relatime - ext4 /dev/sdd rw";
    const ETC: &str = "92 64 8:49 / /etc rw,relatime - ext4 /dev/sdc rw";
    const ETC_IN_MEMORY: &str = "93 64 0:50 / /etc rw,relatime - overlay none rw";
    const BESIDE: &str = "94 64 0:51 / /etc/mach rw - tmpfs none rw";
    let path = "/etc/machine-id";
    let stays = |lines: &[&str], path| id_stays(&lines.join("\n"), path);

    assert_eq!(stays(&[ROOT, RUN, BESIDE], path), Ok(()));
    assert_eq!(stays(&[ROOT, ETC], path), Ok(()));
    for over in [OVER, BOUND] {
        let refused = stays(&[ROOT, RUN, over], path).unwrap_err();
        assert!(
            refused.starts_with("another file is mounted over"),
            "{refused}"
        );
    }
    // The last mount at one place covers the others.
    let refused = stays(&[ROOT, ETC, ETC_IN_MEMORY], path).unwrap_err();
    assert!(refused.contains("of the kind overlay"), "{refused}");
    assert_eq!(stays(&[ROOT, ETC_IN_MEMORY, ETC], path), Ok(()));
    // A link to a file in memory.
    let refused = stays(&[ROOT, RUN], "/run/machine-id").unwrap_err();
    assert!(refused.contains("of the kind tmpfs"), "{refused}");
    assert!(stays(&[], path).is_err());
}

#[test]
fn a_live_system_is_refused() {
    assert!(is_live(
        "BOOT_IMAGE=vmlinuz root=live:CDLABEL=F rd.live.image quiet\n"
    ));
    assert!(!is_live(
        "BOOT_IMAGE=vmlinuz root=UUID=c0a8 ro rd.live.images quiet\n"
    ));
}

/// Two files say here how the system started; the machine is the real one.
#[cfg(target_os = "linux")]
#[test]
fn no_binding_is_made_on_a_machine_that_changes() {
    const ROOT: &str = "64 47 8:48 / / rw,relatime - ext4 /dev/sdd rw,data=ordered\n";
    let id = match std::fs::canonicalize("/etc/machine-id") {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(e) => return println!("no machine id here: {e}"),
    };
    let covered = format!("{ROOT}90 64 0:47 /machine-id {id} ro shared:6 - tmpfs tmpfs rw\n");
    let made_on = |mountinfo: &str, cmdline: &str| {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, text: &str| {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            path.to_string_lossy().into_owned()
        };
        let started = [file("mountinfo", mountinfo), file("cmdline", cmdline)];
        protect_by([&started[0], &started[1]], KEY).map(drop)
    };
    // On a machine that stays, only a missing value refuses.
    let here = Machine::this(TO_MAKE).map(drop);
    println!("the machine here: {here:?}");
    assert_eq!(made_on(ROOT, "root=/dev/sdd quiet\n"), here);
    let refused = made_on(&covered, "root=/dev/sdd quiet\n").unwrap_err();
    assert!(
        refused.starts_with("another file is mounted over"),
        "{refused}"
    );
    let refused = made_on(ROOT, "root=live:CDLABEL=F rd.live.image\n").unwrap_err();
    assert!(refused.starts_with("this is a live system"), "{refused}");
}

/// The real calls. A container can have no machine id, and no UUID of its root file system: its
/// store key is then owner-only, as this machine says.
#[cfg(target_os = "linux")]
#[test]
fn a_linux_store_key_is_tied_to_the_machine() {
    use crate::sealed::first::{run, Host};
    use crate::sealed::{
        ensure_store_key_with, mechanism::Mechanism, open_sealed, seal_owner_only, ProtectionLevel,
        Secret,
    };
    const BOUND: &[Mechanism] = &[Mechanism::Machine];

    let store = tempfile::tempdir().unwrap();
    let level = ensure_store_key_with(store.path(), BOUND).unwrap();
    let expected = match protect(KEY) {
        Ok(_) => ProtectionLevel::ThisMachine,
        Err(reason) => {
            println!("no machine binding here: {reason}");
            ProtectionLevel::OwnerOnly
        }
    };
    println!("the level here: {level:?}");
    assert_eq!(level, expected);
    seal_owner_only(store.path(), &Secret::DaemonToken, b"a token").unwrap();
    // The next process has no key in memory.
    let copy = tempfile::tempdir().unwrap();
    for name in ["store-key", "daemon-token"] {
        std::fs::copy(store.path().join(name), copy.path().join(name)).unwrap();
    }
    let opened = open_sealed(copy.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(opened.unwrap().as_slice(), b"a token");

    // A store of a version with no machine binding moves up to it.
    let weak = tempfile::tempdir().unwrap();
    ensure_store_key_with(weak.path(), &[]).unwrap();
    seal_owner_only(weak.path(), &Secret::DaemonToken, b"a token").unwrap();
    let host = Host {
        mechanisms: BOUND,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    let moved = run(weak.path(), &host, &mut || {});
    assert_eq!(moved.level.unwrap(), expected);
    assert!(moved.undone.is_empty(), "{:?}", moved.undone);
    let opened = open_sealed(weak.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(opened.unwrap().as_slice(), b"a token");
}
