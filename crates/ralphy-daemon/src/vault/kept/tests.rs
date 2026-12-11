use super::*;
use crate::owner_only::is_owner_only;

fn at(peer: &str, checkout: &str) -> PeerCheckout {
    PeerCheckout {
        peer: peer.into(),
        slug: "o/r".into(),
        checkout: checkout.into(),
    }
}

#[test]
fn a_kept_grant_lasts_across_a_restart_in_an_owner_only_file() {
    let store = tempfile::tempdir().expect("a temp store");
    let (main, agent) = (at("peer", ""), at("peer", "agent-1"));
    let kept = Kept::in_store(store.path());
    kept.keep(main.clone(), "one".into()).expect("kept");
    kept.keep(main.clone(), "two".into()).expect("kept");
    let restarted = Kept::in_store(store.path());
    assert_eq!(
        restarted.token(&main).expect("read"),
        Some("two".to_owned())
    );
    assert_eq!(restarted.token(&agent).expect("read"), None);
    let path = KeyStore::in_store(store.path()).peer_grants_path();
    assert!(is_owner_only(&path).expect("the protection reads"));
    restarted.forget(&main).expect("forgotten");
    assert_eq!(kept.token(&main).expect("read"), None);
}

#[test]
fn the_grants_of_a_removed_peer_go() {
    let store = tempfile::tempdir().expect("a temp store");
    let kept = Kept::in_store(store.path());
    kept.keep(at("stays", ""), "one".into()).expect("kept");
    kept.keep(at("removed", ""), "two".into()).expect("kept");
    kept.forget_other_peers(&["stays"]).expect("forgotten");
    assert_eq!(kept.token(&at("removed", "")).expect("read"), None);
    assert_eq!(
        kept.token(&at("stays", "")).expect("read"),
        Some("one".to_owned())
    );
}
