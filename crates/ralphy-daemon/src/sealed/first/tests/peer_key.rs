//! What a start does for the peer key, through the whole first sealing.

use super::*;

/// A stop can leave a copy of the key in clear in a generation with no name.
#[test]
fn a_start_deletes_a_generation_that_no_pointer_names() {
    let scene = Scene::new();
    let unnamed = scene
        .store
        .join("ssh")
        .join("peer_ed25519.8899aabbccddeeff");
    std::fs::write(&unnamed, "a key in clear").unwrap();
    assert_all_done(&scene.seal());
    assert!(!unnamed.exists());
}
