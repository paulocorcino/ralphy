use super::*;

#[test]
fn person_accounts_in_passwd_counts_login_shells_from_uid_1000() {
    let passwd = "\
root:x:0:0:root:/root:/bin/bash
alice:x:1000:1000:Alice:/home/alice:/bin/bash
bob:x:1001:1001:Bob:/home/bob:/usr/bin/zsh
svc:x:999:999::/var/lib/svc:/bin/bash
nobody:x:65534:65534:nobody:/nonexistent:/bin/sh
ghost:x:1002:1002::/home/ghost:/usr/sbin/nologin
";
    assert_eq!(person_accounts_in_passwd(passwd), 2);
}

#[test]
fn person_accounts_in_dscl_counts_uids_from_501() {
    let dscl = "alice 501\nbob 502\n_www 70\nnobody -2\n";
    assert_eq!(person_accounts_in_dscl(dscl), 2);
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[test]
fn person_profiles_count_only_local_user_sids() {
    let profiles = pairs(&[
        ("S-1-5-18", "SYSTEM"),
        ("S-1-5-19", "LOCAL SERVICE"),
        ("S-1-5-21-1-2-3-1001", "alice"),
        ("S-1-5-21-1-2-3-1002", "bob"),
    ]);
    assert_eq!(person_profiles(&profiles, &[]), 2);
}

#[test]
fn an_account_hidden_from_the_sign_in_screen_is_not_a_person() {
    let profiles = pairs(&[
        ("S-1-5-21-1-2-3-1001", "Corcino"),
        ("S-1-5-21-1-2-3-1002", "Ale"),
        ("S-1-5-21-1-2-3-1003", "CodexSandboxOffline"),
    ]);
    let hidden = |value| vec![("codexsandboxoffline".to_owned(), value)];
    assert_eq!(person_profiles(&profiles, &hidden(0)), 2);
    assert_eq!(person_profiles(&profiles, &hidden(1)), 3);
}

#[test]
fn a_host_is_shared_with_a_neighbor_or_a_second_person_account() {
    let cases = [(false, 1, false), (true, 1, true), (false, 2, true)];
    for (neighbor_answers, person_accounts, shared) in cases {
        let facts = HostFacts {
            neighbor_answers,
            person_accounts,
        };
        assert_eq!(is_shared(&facts), shared, "{facts:?}");
    }
}

#[test]
fn inside_wsl_only_person_accounts_decide() {
    assert!(!neighbor_answers(7257, &[], true, |_| true));
    assert!(neighbor_answers(7257, &[], false, |port| port == 7258));
    assert!(
        !neighbor_answers(7257, &[], false, |port| port == 7257),
        "this account's own port is not a neighbor"
    );
}

fn wsl_peer(port: u16, nudge: bool) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: format!("id-{port}"),
        name: "wsl".into(),
        avatar: String::new(),
        address: "127.0.0.1".into(),
        port,
        environment: "wsl".into(),
        os: String::new(),
        token: String::new(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: nudge.then(|| peer::NudgeSpec {
            distro: "Ubuntu".into(),
            unit: "ralphy-daemon.service".into(),
        }),
    }
}

#[test]
fn the_same_persons_wsl_daemon_is_not_a_neighbor() {
    let own = own_wsl_ports(&[wsl_peer(7258, true)]);
    assert!(!neighbor_answers(7257, &own, false, |port| port == 7258));
    let other = own_wsl_ports(&[wsl_peer(7258, false)]);
    assert!(neighbor_answers(7257, &other, false, |port| port == 7258));
}

#[test]
fn a_required_login_without_a_seed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    check_login_ready(dir.path()).unwrap();
    auth::set_require_login_in(dir.path(), true).unwrap();
    setup::first_start(dir.path(), "host").unwrap();
    setup::finish(dir.path()).unwrap();
    let err = check_login_ready(dir.path()).unwrap_err().to_string();
    assert_eq!(err, NO_AUTHENTICATOR);
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir.path())).unwrap();
    check_login_ready(dir.path()).unwrap();
}

#[test]
fn a_required_login_without_a_seed_starts_while_the_setup_is_pending() {
    let dir = tempfile::tempdir().unwrap();
    auth::set_require_login_in(dir.path(), true).unwrap();
    check_login_ready(dir.path()).unwrap();
    setup::first_start(dir.path(), "host").unwrap();
    check_login_ready(dir.path()).unwrap();
}
