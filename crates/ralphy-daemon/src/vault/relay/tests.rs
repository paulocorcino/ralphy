use super::*;
use crate::owner_only::is_owner_only;

/// A temp daemon store and two temp checkouts, `a` with an open vault and `b`.
struct Scene {
    store: tempfile::TempDir,
    a: tempfile::TempDir,
    b: tempfile::TempDir,
}

impl Scene {
    fn new() -> Scene {
        let scene = Scene {
            store: tempfile::tempdir().expect("a temp store"),
            a: tempfile::tempdir().expect("a temp checkout"),
            b: tempfile::tempdir().expect("a temp checkout"),
        };
        scene.open(scene.a.path());
        scene
    }

    /// A key store read again from disk, as a daemon that restarted reads it.
    fn keys(&self) -> KeyStore {
        KeyStore::in_store(self.store.path())
    }

    /// Marks the vault of `checkout` open: its identity is in the key store.
    fn open(&self, checkout: &Path) {
        let keys = self.keys();
        keys.make_dir().expect("the key store folder");
        let identity = keys.identity_path(checkout).expect("the identity path");
        std::fs::write(identity, "identity").expect("the identity file");
    }

    fn holds(&self, token: &str, checkout: &Path) -> bool {
        holds(self.store.path(), token.as_bytes(), checkout)
    }
}

#[test]
fn a_grant_lasts_across_a_restart_and_only_its_hash_is_kept_owner_only() {
    let scene = Scene::new();
    let (a, b) = (scene.a.path(), scene.b.path());
    let token = make(scene.store.path(), a).expect("a grant");
    assert!(scene.holds(&token, a), "a daemon that restarted holds it");
    assert!(
        !scene.holds(&"0".repeat(64), a),
        "a token this daemon never made"
    );
    scene.open(b);
    assert!(!scene.holds(&token, b), "a grant of another checkout");
    let path = scene.keys().grants_path(a).expect("the grants path");
    assert!(is_owner_only(&path).expect("the protection reads"));
    let kept = std::fs::read_to_string(&path).expect("the grants file");
    assert!(!kept.contains(&token), "only the hash is kept: {kept}");
}

#[test]
fn a_grant_ends_with_its_checkout_or_when_the_vault_closes() {
    let scene = Scene::new();
    let a = scene.a.path();
    let ended = make(scene.store.path(), a).expect("a grant");
    end_checkout(&scene.keys(), a).expect("the grants end");
    assert!(!scene.holds(&ended, a), "a new password or a pick ends it");
    let closed = make(scene.store.path(), a).expect("a grant");
    let identity = scene.keys().identity_path(a).expect("the identity path");
    std::fs::remove_file(identity).expect("the vault closes");
    assert!(
        !scene.holds(&closed, a),
        "a closed vault asks for the password"
    );
}

#[test]
fn a_new_grant_past_the_most_kept_drops_the_oldest() {
    let scene = Scene::new();
    let a = scene.a.path();
    let tokens: Vec<String> = (0..=MOST_GRANTS)
        .map(|_| make(scene.store.path(), a).expect("a grant"))
        .collect();
    let mut held = tokens.iter().map(|token| scene.holds(token, a));
    assert_eq!(held.next(), Some(false), "the oldest is dropped");
    assert!(held.all(|holds| holds), "the others hold");
}
