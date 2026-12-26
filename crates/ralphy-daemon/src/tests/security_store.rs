//! The security state and the stores behind it: TOTP, password and token.

use super::*;

#[test]
fn security_state_reflects_the_stores() {
    let dir = tempfile::tempdir().unwrap();
    // Empty store → every factor unset.
    let s = security_state_at(dir.path());
    assert!(!s.token_set && !s.password_set && !s.totp_enrolled && !s.require_login);
    assert!(!s.remote_images, "remote images are off by default");
    // Writing a seed flips totp_enrolled — but require_login is now the
    // PERSISTED opt-in flag (amendment §A), NOT derived from the seed.
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir.path())).unwrap();
    let s = security_state_at(dir.path());
    assert!(
        s.totp_enrolled && !s.require_login,
        "seed → enrolled, but require_login stays off until opted in"
    );
    // Setting the flag flips require_login on its own.
    auth::set_require_login_in(dir.path(), true).unwrap();
    assert!(
        security_state_at(dir.path()).require_login,
        "the flag drives require_login"
    );
    auth::set_remote_images_in(dir.path(), true).unwrap();
    let s = security_state_at(dir.path());
    assert!(s.remote_images, "the flag drives remote_images");
    assert!(
        !s.token_set && !s.password_set,
        "the two flags set no other factor"
    );
}

#[test]
fn enroll_totp_is_mint_once_with_ralphy_uri() {
    let dir = tempfile::tempdir().unwrap();
    let (uri, minted) = enroll_totp_at(dir.path()).unwrap();
    assert!(minted, "first enrol mints");
    assert!(
        uri.starts_with("otpauth://totp/ralphy:"),
        "the real provisioning URI; got {uri}"
    );
    let secret_of = |u: &str| {
        u.split("secret=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .unwrap()
            .to_owned()
    };
    let (uri2, minted2) = enroll_totp_at(dir.path()).unwrap();
    assert!(!minted2, "second enrol does not re-mint");
    assert_eq!(secret_of(&uri), secret_of(&uri2), "same secret returned");
}

#[test]
fn enroll_then_confirm_arms_the_live_seed() {
    let dir = tempfile::tempdir().unwrap();
    // Seed the PENDING slot with the RFC vector so we know a valid code.
    totp::save_seed_to(
        &totp::Seed::from_bytes(b"12345678901234567890".to_vec()),
        &totp::pending_seed_path_in(dir.path()),
    )
    .unwrap();
    // Pending enrolment does not count as enrolled yet.
    assert!(
        !security_state_at(dir.path()).totp_enrolled,
        "a pending seed is not enrolled"
    );
    // A wrong code arms nothing.
    assert!(!confirm_totp_at(dir.path(), "999999", 59).unwrap());
    assert!(!security_state_at(dir.path()).totp_enrolled);
    // The RFC vector code (T=59 → 287082) confirms and arms the live seed.
    assert!(confirm_totp_at(dir.path(), "287082", 59).unwrap());
    assert!(
        security_state_at(dir.path()).totp_enrolled,
        "confirming arms TOTP"
    );
    // Revoke clears both live and (already-consumed) pending.
    revoke_totp_at(dir.path()).unwrap();
    assert!(!security_state_at(dir.path()).totp_enrolled);
}

/// A login that is on with no seed lets nobody in, so the revoke of a live seed turns it off. A
/// cancelled enrolment has no live seed, and leaves it on.
#[test]
fn only_the_revoke_of_a_live_seed_turns_the_required_login_off() {
    let dir = tempfile::tempdir().unwrap();
    auth::set_require_login_in(dir.path(), true).unwrap();
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::pending_seed_path_in(dir.path())).unwrap();
    revoke_totp_at(dir.path()).unwrap();
    assert!(auth::require_login_enabled_in(dir.path()));

    totp::save_seed_to(&seed, &totp::seed_path_in(dir.path())).unwrap();
    revoke_totp_at(dir.path()).unwrap();
    assert!(!auth::require_login_enabled_in(dir.path()));
}

/// A proxy keeps forwarding to a daemon with a public name, so no change in the browser may
/// open it.
#[test]
fn a_public_name_keeps_the_login_and_the_authenticator() {
    let dir = tempfile::tempdir().unwrap();
    let toml = dir.path().join("daemon.toml");
    listen::store_public_names(&toml, &["ralphy.example.com".to_owned()]).unwrap();
    assert!(auth::require_login_enabled_in(dir.path()), "with no marker");
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(dir.path())).unwrap();
    assert!(revoke_totp_at(dir.path()).is_err());
    assert!(totp::load_seed_from(&totp::seed_path_in(dir.path()))
        .unwrap()
        .is_some());
    assert!(require_login_at(dir.path(), false).is_err());

    listen::store_public_names(&toml, &[]).unwrap();
    assert!(revoke_totp_at(dir.path()).is_ok());
}

#[test]
fn a_seed_that_cannot_be_deleted_keeps_the_required_login() {
    let dir = tempfile::tempdir().unwrap();
    auth::set_require_login_in(dir.path(), true).unwrap();
    // A folder in the place of the seed: the delete of a file fails on every system.
    std::fs::create_dir(totp::seed_path_in(dir.path())).unwrap();
    assert!(revoke_totp_at(dir.path()).is_err());
    assert!(auth::require_login_enabled_in(dir.path()));
}

#[test]
fn a_password_that_does_not_open_refuses_the_required_login() {
    let dir = tempfile::tempdir().unwrap();
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(dir.path())).unwrap();
    std::fs::write(password::password_path_in(dir.path()), "RALPHY-SEALED 1\n").unwrap();
    assert!(require_login_at(dir.path(), true).is_err());
    assert!(!auth::require_login_enabled_in(dir.path()));
}

#[test]
fn set_password_round_trips_set_then_clear() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        set_password_at(dir.path(), Some("pw")).unwrap(),
        "set → true"
    );
    assert!(
        security_state_at(dir.path()).password_set,
        "state reflects the set"
    );
    let record = std::fs::read_to_string(password::password_path_in(dir.path())).unwrap();
    assert!(
        record.starts_with("pbkdf2-sha1$1300000$"),
        "a new hash uses the production count: {record}"
    );
    assert!(!set_password_at(dir.path(), None).unwrap(), "clear → false");
    assert!(
        !security_state_at(dir.path()).password_set,
        "state reflects the clear"
    );
}

/// A first sealing or a move up can have read the file: it would write it again.
#[test]
fn a_factor_is_deleted_under_the_store_lock() {
    type Delete = fn(&Path) -> Result<()>;
    let dir = tempfile::tempdir().unwrap();
    let live = totp::seed_path_in(dir.path());
    let pending = totp::pending_seed_path_in(dir.path());
    let hash = password::password_path_in(dir.path());
    for path in [&live, &pending] {
        totp::save_seed_to(&totp::generate_seed(), path).unwrap();
    }
    set_password_at(dir.path(), Some("pw")).unwrap();
    let deletes: [(_, Delete); 3] = [
        (&live, totp::revoke_seed_at),
        (&pending, totp::revoke_seed_at),
        (&hash, password::clear_at),
    ];
    for (path, delete) in deletes {
        let name = path.display();
        let lock = sealed::StoreLock::take(dir.path()).unwrap();
        std::thread::scope(|threads| {
            let done = threads.spawn(|| delete(path));
            std::thread::sleep(Duration::from_millis(200));
            assert!(
                !done.is_finished() && path.exists(),
                "{name}: it did not wait"
            );
            drop(lock);
            done.join().unwrap().unwrap();
        });
        assert!(!path.exists(), "{name}");
    }
}

#[test]
fn remint_token_yields_a_new_distinct_token() {
    let dir = tempfile::tempdir().unwrap();
    remint_token_at(dir.path()).unwrap();
    let first = auth::load_token_from(&auth::token_path_in(dir.path()))
        .unwrap()
        .expect("token written");
    assert_eq!(first.len(), 64, "64-hex token");
    remint_token_at(dir.path()).unwrap();
    let second = auth::load_token_from(&auth::token_path_in(dir.path()))
        .unwrap()
        .unwrap();
    assert_ne!(first, second, "remint rotates the token");
}

#[test]
fn require_login_gate_needs_an_enrolled_seed() {
    let dir = tempfile::tempdir().unwrap();
    // Enabling with no seed is refused; disabling is always Ok.
    assert!(require_login_at(dir.path(), true).is_err());
    assert!(require_login_at(dir.path(), false).is_ok());
    // With a seed enrolled, enabling is Ok.
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir.path())).unwrap();
    assert!(require_login_at(dir.path(), true).is_ok());
}

#[test]
fn a_factor_that_does_not_open_is_set_and_named() {
    use crate::sealed::Secret;

    let dir = tempfile::tempdir().unwrap();
    // A sealed file in a store with no store key.
    for secret in [Secret::DaemonToken, Secret::PasswordHash, Secret::TotpSeed] {
        std::fs::write(secret.path_in(dir.path()), b"RALPHY-SEALED 1\n").unwrap();
    }
    let s = security_state_at(dir.path());
    assert!(s.token_set && s.password_set && s.totp_enrolled);
    let seed = "the authenticator seed cannot be used: the store key is missing";
    assert_eq!(
        s.unusable,
        [
            "the daemon token cannot be used: the store key is missing",
            "the login password cannot be used: the store key is missing",
            seed,
        ]
    );
    let refused = require_login_at(dir.path(), true).unwrap_err();
    assert_eq!(refused.to_string(), seed, "not \"totp not enrolled\"");
}

#[test]
fn the_state_names_the_level_and_each_closed_secret() {
    use crate::sealed::{self, Secret};

    let dir = tempfile::tempdir().unwrap();
    assert_eq!(security_state_at(dir.path()).protection_level, None);
    std::fs::write(
        Secret::PasswordHash.path_in(dir.path()),
        b"RALPHY-SEALED 1\n",
    )
    .unwrap();
    sealed::keep_standing(dir.path(), &sealed::first_sealing(dir.path(), &[]));
    let s = security_state_at(dir.path());
    let header = sealed::protection_level(dir.path())
        .unwrap()
        .map(sealed::ProtectionLevel::wire);
    assert!(header.is_some(), "the first sealing made the store key");
    assert_eq!(s.protection_level, header);
    assert_eq!(s.secrets_closed.len(), 1);
    assert!(s.secrets_closed[0].starts_with("The login password does not open"));
}
