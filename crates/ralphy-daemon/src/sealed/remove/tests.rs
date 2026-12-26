use super::*;
use crate::sealed::{open_sealed, seal_owner_only};

#[test]
fn a_removed_token_is_absent_and_a_second_removal_is_no_error() {
    let store = tempfile::tempdir().unwrap();
    seal_owner_only(store.path(), &Secret::DriveToken, b"{}").unwrap();
    assert!(Secret::DriveToken.path_in(store.path()).exists());
    remove_sealed(store.path(), &Secret::DriveToken).unwrap();
    assert!(!Secret::DriveToken.path_in(store.path()).exists());
    assert!(open_sealed(store.path(), &Secret::DriveToken)
        .unwrap()
        .is_none());
    remove_sealed(store.path(), &Secret::DriveToken).unwrap();
}
