use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::{open_sealed, seal_owner_only, store_key};
use super::*;
use crate::telegram_state::{config_path_in, legacy, token_in_settings};
use crate::vault::{grant_holds, make_grant};

mod move_up;
mod peer_key;
mod peers;
mod settings;

const BOT: &str = "token = \"123:abc\"\nchat_id = 42\n";
/// [`BOT`] after its token moved to its own file.
const BOT_SETTINGS: &str = "chat_id = 42\n";

/// The operator's store with a plain value for every secret, two checkouts that issued a relay
/// grant each, and the old Telegram config outside the store.
struct Scene {
    root: tempfile::TempDir,
    store: PathBuf,
    grants: Vec<(PathBuf, String)>,
}

impl Scene {
    fn new() -> Scene {
        let root = tempfile::tempdir().unwrap();
        let store = root.path().join("store");
        for secret in every_secret() {
            seal_owner_only(&store, &secret, value_of(&secret).as_bytes()).unwrap();
        }
        std::fs::write(root.path().join("config.toml"), BOT).unwrap();
        // The passphrase of a peer key that is not the one in use is deleted.
        let pointer = r#"{"version":1,"current":"0011223344556677"}"#;
        std::fs::write(store.join("ssh").join("peer-key.json"), pointer).unwrap();
        let key = store.join("ssh").join("peer_ed25519.0011223344556677");
        std::fs::write(key, "a peer key").unwrap();
        let grants = ["a", "b"].map(|name| {
            let checkout = root.path().join(name);
            std::fs::create_dir(&checkout).unwrap();
            let grant = make_grant(&store, &checkout).unwrap();
            (checkout, grant)
        });
        let scene = Scene {
            root,
            store,
            grants: grants.into(),
        };
        // A checkout holds a grant only while its vault is open: its identity is kept.
        for id in ids_with_grants(&scene.store) {
            let identity = Secret::VaultIdentity { id };
            seal_owner_only(&scene.store, &identity, b"an identity").unwrap();
        }
        assert_eq!(scene.held(), 2);
        scene
    }

    fn old_telegram_config(&self) -> PathBuf {
        self.root.path().join("config.toml")
    }

    /// Runs the first sealing with `operator` as the operator's store.
    fn seal_as(&self, operator: &Path, reached: &mut dyn FnMut()) -> FirstSealing {
        let old = self.old_telegram_config();
        let host = Host {
            mechanisms: &[],
            delete_old_telegram_config: &|store| {
                legacy::delete_after_copy(store, &old, Some(operator))
            },
            in_settings: &[token_in_settings()],
            add_passphrase: &no_old_key,
        };
        run(&self.store, &host, reached)
    }

    fn seal(&self) -> FirstSealing {
        self.seal_as(&self.store, &mut || {})
    }

    /// How many of the grants made before the sealing still hold.
    fn held(&self) -> usize {
        let holds = |(checkout, grant): &&(PathBuf, String)| {
            grant_holds(&self.store, grant.as_bytes(), checkout)
        };
        self.grants.iter().filter(holds).count()
    }

    fn file_of(&self, secret: &Secret) -> Vec<u8> {
        std::fs::read(secret.path_in(&self.store)).unwrap()
    }

    fn record(&self) -> serde_json::Value {
        let record = std::fs::read(self.store.join("sealing.json")).unwrap();
        serde_json::from_slice(&record).unwrap()
    }
}

/// The peer key of an older version has its own tests, beside `peer::key`.
fn no_old_key(_: &crate::peer::key::NewKey<'_>) -> anyhow::Result<()> {
    panic!("a peer key was encrypted")
}

fn every_secret() -> Vec<Secret> {
    let ids = [
        Secret::VaultIdentity {
            id: "a1".to_owned(),
        },
        Secret::VaultIdentity {
            id: "b2".to_owned(),
        },
        Secret::OldVaultIdentity {
            id: "a1".to_owned(),
        },
        Secret::PeerToken {
            id: "p1".to_owned(),
        },
        Secret::PeerKeyPassphrase {
            generation: "0011223344556677".to_owned(),
        },
    ];
    secret::ONE_PER_STORE.into_iter().chain(ids).collect()
}

/// A value with a line end, which an editor leaves: it is kept too. The Telegram token is the
/// one of [`BOT`], as a stopped move leaves it.
fn value_of(secret: &Secret) -> String {
    if *secret == Secret::TelegramToken {
        return "123:abc".to_owned();
    }
    format!("the value of {secret:?}\n")
}

/// The ids of the checkouts that issued a grant, from the names of their files.
fn ids_with_grants(store: &Path) -> Vec<String> {
    let names = std::fs::read_dir(store.join("vaults")).unwrap();
    names
        .map(|item| item.unwrap().file_name().into_string().unwrap())
        .filter_map(|name| Some(name.strip_suffix(".grants.json")?.to_owned()))
        .filter(|id| id != "peers")
        .collect()
}

fn assert_all_done(result: &FirstSealing) {
    assert!(matches!(result.level, Ok(ProtectionLevel::OwnerOnly)));
    assert!(result.closed.is_empty(), "{:?}", result.closed);
    assert!(result.undone.is_empty(), "{:?}", result.undone);
}

fn assert_every_value_opens(scene: &Scene, when: &str) {
    for secret in every_secret() {
        let value = open_sealed(&scene.store, &secret)
            .unwrap_or_else(|e| panic!("{when}: {e}"))
            .unwrap_or_else(|| panic!("{when}: the {secret} is gone"));
        assert_eq!(value.as_slice(), value_of(&secret).as_bytes(), "{when}");
    }
}

/// Every file of `folder`, with its bytes.
fn files_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for item in std::fs::read_dir(folder).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            files.extend(files_in(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap();
            files.push((path, bytes));
        }
    }
    files.sort();
    files
}

#[test]
fn every_secret_is_sealed_with_its_value() {
    let scene = Scene::new();
    assert_every_value_opens(&scene, "before");
    assert_all_done(&scene.seal());
    for secret in every_secret() {
        assert!(blob::is_sealed(&scene.file_of(&secret)), "{secret}");
    }
    assert_every_value_opens(&scene, "after");
    assert_eq!(
        scene.record(),
        serde_json::json!({
            "version": 1,
            "secrets": {
                "daemon-token": "sealed",
                "totp-seed": "sealed",
                "totp-pending-seed": "sealed",
                "device-key": "sealed",
                "password-hash": "sealed",
                "peer-grants": "sealed",
                "telegram-token": "sealed",
                "events-tokens": "sealed",
                "drive-token": "sealed",
                "vault-identity": "sealed",
                "peer-token": "sealed",
                "peer-key-passphrase": "sealed",
            },
            "done": ["old-telegram-config", "issued-grants"],
            "pending": ["daemon-token"],
        })
    );
    let files = files_in(&scene.store);
    assert_all_done(&scene.seal());
    assert_eq!(files_in(&scene.store), files, "the next start writes again");
}

/// The run is cut after each of its writes in turn, as a daemon that is killed there.
#[test]
fn a_stop_after_any_step_is_resumed() {
    let mut stops = 0;
    loop {
        let scene = Scene::new();
        let mut left = stops;
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scene.seal_as(&scene.store, &mut || {
                if left == 0 {
                    std::panic::resume_unwind(Box::new("stopped"));
                }
                left -= 1;
            })
        }))
        .is_err();
        let when = format!("a stop after write {stops}");
        assert_every_value_opens(&scene, &when);
        assert_all_done(&scene.seal());
        assert_every_value_opens(&scene, &when);
        for secret in every_secret() {
            assert!(blob::is_sealed(&scene.file_of(&secret)), "{when}: {secret}");
        }
        assert_eq!(scene.held(), 0, "{when}");
        assert!(!scene.old_telegram_config().exists(), "{when}");
        assert_eq!(
            std::fs::read_to_string(config_path_in(&scene.store)).unwrap(),
            BOT_SETTINGS,
            "{when}"
        );
        if !stopped {
            break;
        }
        stops += 1;
    }
    // The store key, 16 secrets, 12 kinds, the 2 steps with their records, and the Telegram
    // settings with no token.
    assert_eq!(stops, 1 + 16 + 12 + 2 * 2 + 1);
}

#[test]
fn a_plain_file_is_refused_after_sealing() {
    let scene = Scene::new();
    // A kind with no file is sealed for good too.
    std::fs::remove_file(Secret::PasswordHash.path_in(&scene.store)).unwrap();
    assert_all_done(&scene.seal());
    for secret in every_secret() {
        std::fs::write(secret.path_in(&scene.store), value_of(&secret)).unwrap();
    }
    for start in ["the same start", "the next start"] {
        for secret in every_secret() {
            let error = open_sealed(&scene.store, &secret).unwrap_err();
            assert!(matches!(error.reason, Reason::Plain), "{start}: {error}");
            assert_eq!(scene.file_of(&secret), value_of(&secret).as_bytes());
        }
        scene.seal();
    }
}

/// A sealed file that lost its start, or was cut, is not a plain value: it is left as it is, and
/// the other kinds are sealed.
#[test]
fn a_damaged_sealed_file_is_never_sealed_again() {
    let scene = Scene::new();
    super::super::ensure_store_key_with(&scene.store, &[]).unwrap();
    let secret = Secret::DaemonToken;
    seal_owner_only(&scene.store, &secret, b"a token").unwrap();
    let good = scene.file_of(&secret);
    let cut = (0..good.len()).map(|len| good[..len].to_vec());
    let changed = (0..good.len()).map(|at| {
        let mut file = good.clone();
        file[at] ^= 1;
        file
    });
    for damaged in cut.chain(changed) {
        std::fs::write(secret.path_in(&scene.store), &damaged).unwrap();
        let result = scene.seal();
        assert_eq!(scene.file_of(&secret), damaged);
        let closed: Vec<_> = result.closed.iter().map(|e| &e.secret).collect();
        assert_eq!(closed, [&secret], "{damaged:?}");
        let sealed = scene.record()["secrets"].clone();
        assert!(sealed.get("daemon-token").is_none());
        assert_eq!(sealed.as_object().unwrap().len(), 11);
    }
}

/// Every secret opens, so nothing asks the operator to delete one: the log has the failure.
#[test]
fn a_record_that_cannot_be_written_closes_no_secret() {
    let store = tempfile::tempdir().unwrap();
    let record = store.path().join("sealing.json");
    // The store key, a step with its record, and eight kinds: the kind of the vault identities
    // is recorded next.
    let mut writes = 0;
    let host = Host {
        mechanisms: &[],
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &no_old_key,
    };
    let result = run(store.path(), &host, &mut || {
        writes += 1;
        if writes == 12 {
            std::fs::remove_file(&record).unwrap();
            std::fs::create_dir(&record).unwrap();
        }
    });
    assert!(matches!(result.level, Ok(ProtectionLevel::OwnerOnly)));
    assert!(result.closed.is_empty(), "{:?}", result.closed);
    let undone = format!("{:?}", result.undone);
    let named = "recording that the vault-identity is sealed";
    assert!(undone.contains(named), "{undone}");
}

#[test]
fn a_store_key_that_does_not_open_changes_nothing() {
    let scene = Scene::new();
    std::fs::write(scene.store.join("store-key"), "RALPHY-STORE-KEY 1 none\n").unwrap();
    let files = files_in(scene.root.path());
    let result = scene.seal();
    assert!(matches!(result.level, Err(StoreKeyError::Damaged)));
    assert_eq!(files_in(scene.root.path()), files);
}

#[test]
fn the_old_telegram_config_is_deleted() {
    let scene = Scene::new();
    let (old, copy) = (scene.old_telegram_config(), config_path_in(&scene.store));
    // A scratch store: the file is the operator's, and stays.
    let operator = scene.root.path().join("operator");
    std::fs::create_dir(&operator).unwrap();
    assert_all_done(&scene.seal_as(&operator, &mut || {}));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), BOT);
    assert!(!copy.exists());

    let scene = Scene::new();
    let (old, copy) = (scene.old_telegram_config(), config_path_in(&scene.store));
    assert_all_done(&scene.seal());
    assert!(!old.exists());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), BOT_SETTINGS);
}

#[test]
fn the_issued_grants_end_once() {
    let scene = Scene::new();
    // The folder of a checkout can be away at the first start, as on a disk that is not there.
    let (checkout, _) = &scene.grants[1];
    let away = scene.root.path().join("away");
    std::fs::rename(checkout, &away).unwrap();
    assert_all_done(&scene.seal());
    std::fs::rename(&away, checkout).unwrap();
    assert_eq!(scene.held(), 0);

    let new = make_grant(&scene.store, checkout).unwrap();
    assert_all_done(&scene.seal());
    assert!(
        grant_holds(&scene.store, new.as_bytes(), checkout),
        "a grant made after the first sealing ends at the next start"
    );
}

/// The second run starts while the first one holds the lock.
#[test]
fn a_second_daemon_finds_the_work_done() {
    let scene = Scene::new();
    let deleted = AtomicUsize::new(0);
    let delete = |_: &Path| {
        deleted.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let start = |reached: &mut dyn FnMut()| {
        let host = Host {
            mechanisms: &[],
            delete_old_telegram_config: &delete,
            in_settings: &[],
            add_passphrase: &no_old_key,
        };
        run(&scene.store, &host, reached)
    };
    std::thread::scope(|threads| {
        let mut second = None;
        let first = start(&mut || {
            if second.is_none() {
                second = Some(threads.spawn(|| start(&mut || {})));
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
        assert_all_done(&first);
        assert_all_done(&second.unwrap().join().unwrap());
    });
    assert_eq!(deleted.load(Ordering::Relaxed), 1);
    assert_every_value_opens(&scene, "after both");
}

/// The store key can be made and a secret be sealed by another process before its kind is
/// recorded: that file is opened, not written again.
#[test]
fn a_secret_that_is_sealed_already_is_not_written_again() {
    let scene = Scene::new();
    super::super::ensure_store_key_with(&scene.store, &[]).unwrap();
    let secret = Secret::DeviceKey;
    seal_owner_only(&scene.store, &secret, value_of(&secret).as_bytes()).unwrap();
    let file = scene.file_of(&secret);
    assert!(store_key::open(&scene.store).unwrap().is_some());
    assert_all_done(&scene.seal());
    assert_eq!(scene.file_of(&secret), file);
}
