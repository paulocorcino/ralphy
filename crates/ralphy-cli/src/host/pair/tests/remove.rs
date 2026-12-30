use super::*;

/// The descriptor of a host that the peer key of `store` signs in to; it makes the key.
fn paired_with_the_peer_key(store: &Path, dest: &str) -> PeerDescriptor {
    ensure_peer_key(store, fake_keygen).unwrap();
    let mut d = description("linux");
    d.token = Some("host-tok".to_owned());
    let mut host = peer::paired_descriptor(&d, dest, 7402, None).unwrap();
    host.tunnel.as_mut().unwrap().uses_peer_key = true;
    host
}

/// A store with the peer key and a paired descriptor signed in with it.
pub(in crate::host::pair) fn paired_store() -> (tempfile::TempDir, PeerDescriptor) {
    let store = tempfile::tempdir().unwrap();
    let host = paired_with_the_peer_key(store.path(), "svrapp");
    peer::write_descriptor(store.path(), &host).unwrap();
    (store, host)
}

pub(in crate::host::pair) fn linux_keys_host() -> FakeHost {
    FakeHost::before_doctor()
        .answer("uname -s", out(0, "Linux\n", ""))
        .answer("cat >", out(0, "", ""))
        .answer("cat .ssh/authorized_keys", out(0, KEYS, ""))
        .answer("describe", out(0, &json(&description("linux")), ""))
        .answer("rotate-token", out(0, "access token: changed\n", ""))
        .answer("daemon restart", out(0, "", ""))
}

fn descriptor_file(store: &Path) -> PathBuf {
    peers_dir(store).join(format!("{HOST_ID}.toml"))
}

#[test]
fn remove_deletes_exactly_our_line_and_forgets_the_descriptor() {
    let (store, host) = paired_store();
    assert_eq!(find_host(store.path(), "svrapp").unwrap(), host);
    assert_eq!(find_host(store.path(), HOST_ID).unwrap(), host);
    let mut fake = linux_keys_host();
    let mut printed = Report::text(Vec::new());
    remove(&mut fake, store.path(), &host, Also::Nothing, &mut printed).unwrap();

    let write = fake
        .calls
        .iter()
        .find(|c| c.1.contains("cat >"))
        .expect("the keys file was written");
    assert_eq!(
        String::from_utf8(write.2.clone()).unwrap(),
        "ssh-ed25519 OTHER me@laptop\nssh-ed25519 BODY2 ralphy-peer@forge\n"
    );
    let key = current_key_path(store.path()).unwrap().unwrap();
    assert!(fake
        .calls
        .iter()
        .all(|c| c.0.as_deref() == Some(key.as_path())));
    for sent in fake.commands() {
        for word in ["restart", "uninstall", "rotate-token", "stop"] {
            assert!(!sent.contains(word), "{sent}");
        }
    }
    assert!(!descriptor_file(store.path()).exists());
    let printed = String::from_utf8(printed.into_inner()).unwrap();
    assert!(
        printed.contains("closes when the daemon restarts"),
        "{printed}"
    );
}

#[test]
fn remove_rotate_token_rotates_then_restarts() {
    let (store, host) = paired_store();
    let mut fake = linux_keys_host();
    let mut printed = Report::text(Vec::new());
    remove(
        &mut fake,
        store.path(),
        &host,
        Also::RotateToken,
        &mut printed,
    )
    .unwrap();
    let rotate = fake.index_of("rotate-token").expect("rotated");
    let restart = fake.index_of("daemon restart").expect("restarted");
    let write = fake.index_of("cat >").expect("keys written");
    assert!(rotate < restart && restart < write, "{:?}", fake.commands());
    let printed = String::from_utf8(printed.into_inner()).unwrap();
    assert!(printed.contains("now disconnected"), "{printed}");
    assert!(!descriptor_file(store.path()).exists());
}

#[test]
fn the_token_stays_while_nobody_agreed_to_close_the_consoles() {
    let (store, host) = paired_store();
    let mut busy = description("linux");
    busy.open_consoles = Some(1);
    let mut fake = FakeHost::before_doctor().answer("describe", out(0, &json(&busy), ""));
    fake.answers.append(&mut linux_keys_host().answers);
    let mut report = Report::json(Vec::new());
    let err = remove(
        &mut fake,
        store.path(),
        &host,
        Also::RotateToken,
        &mut report,
    )
    .unwrap_err();
    report.failed(&err).unwrap();
    let printed = String::from_utf8(report.into_inner()).unwrap();
    assert!(printed.contains(r#""kind":"closes_consoles""#), "{printed}");
    assert!(
        !printed.contains("--yes"),
        "the ADE has a button: {printed}"
    );
    assert!(fake.index_of("rotate-token").is_none());
    assert!(descriptor_file(store.path()).exists());
}

#[test]
fn remove_host_silent_prints_the_line() {
    let (store, host) = paired_store();
    let mut fake = FakeHost::before_doctor().answer(
        "uname -s",
        out(
            255,
            "",
            "ssh: connect to host svrapp port 22: Connection timed out\r\n",
        ),
    );
    let err = remove(
        &mut fake,
        store.path(),
        &host,
        Also::Nothing,
        &mut Report::text(Vec::new()),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains(PUBLIC), "{err}");
    assert!(err.contains("remains on svrapp"), "{err}");
    assert_eq!(fake.calls.len(), 1);
    assert!(!descriptor_file(store.path()).exists());
}

#[test]
fn remove_finds_no_unknown_host() {
    let (store, _) = paired_store();
    let err = find_host(store.path(), "nope").unwrap_err().to_string();
    assert!(err.contains("svrapp"), "{err}");
}

#[test]
fn remove_on_a_windows_admin_changes_the_shared_keys_file() {
    let (store, host) = paired_store();
    let mut fake = FakeHost::before_doctor()
        .answer(
            "uname -s",
            out(
                9009,
                "",
                "'uname' is not recognized as an internal or external command,\r\n",
            ),
        )
        .answer(
            "cmd.exe /c ver",
            out(0, "\r\nMicrosoft Windows [Version 10.0.26200.1]\r\n", ""),
        )
        .answer(
            "--- groups",
            out(
                0,
                "--- groups \r\nBUILTIN\\Administrators  Alias  S-1-5-32-544  Mandatory group\r\n",
                "",
            ),
        )
        .answer("$c = 3", out(0, "", ""))
        .answer("if exist", out(0, &format!("{PUBLIC}\r\n"), ""));
    remove(
        &mut fake,
        store.path(),
        &host,
        Also::Nothing,
        &mut Report::text(Vec::new()),
    )
    .unwrap();
    let shared = r"C:\ProgramData\ssh\administrators_authorized_keys";
    let written = fake.index_of("$c = 3").expect("the keys file was written");
    let (_, command, text) = &fake.calls[written];
    assert!(command.contains(shared), "{command}");
    assert_eq!(text, b"", "no other line was there");
    assert!(!descriptor_file(store.path()).exists());
}

#[test]
fn remove_stops_on_a_changed_host_key_and_keeps_the_descriptor() {
    let (store, host) = paired_store();
    let mut fake = FakeHost::before_doctor().answer(
        "uname -s",
        out(
            255,
            "",
            "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\r\n",
        ),
    );
    let err = remove(
        &mut fake,
        store.path(),
        &host,
        Also::Nothing,
        &mut Report::text(Vec::new()),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("has changed"), "{err}");
    assert!(descriptor_file(store.path()).exists());
}

#[test]
fn remove_rotate_token_on_a_silent_host_keeps_the_descriptor() {
    let (store, host) = paired_store();
    let mut fake = FakeHost::before_doctor().answer(
        "uname -s",
        out(
            255,
            "",
            "ssh: connect to host svrapp port 22: Connection refused\r\n",
        ),
    );
    let err = remove(
        &mut fake,
        store.path(),
        &host,
        Also::RotateToken,
        &mut Report::text(Vec::new()),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("not changed"), "{err}");
    assert!(descriptor_file(store.path()).exists());
}

/// A paired host saved by its address, which has a name on the local network.
pub(in crate::host) fn paired_by_name() -> (tempfile::TempDir, PeerDescriptor) {
    let store = tempfile::tempdir().unwrap();
    let mut host = paired_with_the_peer_key(store.path(), "paulo@192.168.1.20");
    host.tunnel.as_mut().unwrap().local_name = Some("svr".to_owned());
    peer::write_descriptor(store.path(), &host).unwrap();
    (store, host)
}

#[test]
fn remove_reaches_a_host_whose_address_changed_by_its_name() {
    let (store, host) = paired_by_name();
    let timed_out = "ssh: connect to host 192.168.1.20 port 22: Connection timed out\r\n";
    let mut fake = linux_keys_host();
    fake.answers
        .insert(0, ("uname -s".to_owned(), out(255, "", timed_out)));
    remove(
        &mut fake,
        store.path(),
        &host,
        Also::Nothing,
        &mut Report::text(Vec::new()),
    )
    .unwrap();

    let by_name = [
        "-o",
        "HostName=svr.local",
        "-o",
        "HostKeyAlias=192.168.1.20",
        "-o",
        "StrictHostKeyChecking=yes",
    ];
    assert!(fake.options[0].is_empty(), "the saved address goes first");
    assert!(
        fake.options[1..].iter().all(|o| *o == by_name),
        "{:?}",
        fake.options
    );
    assert!(fake.index_of("cat >").is_some(), "the key line was removed");
    assert!(!descriptor_file(store.path()).exists());
}

/// It answers by its name, and it does not accept the key.
#[test]
fn a_refusal_by_name_is_the_answer_of_the_host() {
    let refused = out(255, "", "me@svr.local: Permission denied (publickey).");
    let mut fake = FakeHost::default()
        .answer("uname -s", out(255, "", "Connection timed out"))
        .answer("uname -s", refused.clone());
    let by_name = vec!["-o".to_owned(), "HostName=svr.local".to_owned()];
    let answer = super::super::reach::reach(&mut fake, None, Some(by_name.clone())).unwrap();
    assert_eq!(answer, refused);
    assert_eq!(fake.current, by_name);
}

/// A token that does not open is the case where the operator removes the host and adds it again.
#[test]
fn a_removed_host_leaves_no_token() {
    let (store, host) = paired_store();
    let id = HOST_ID.to_owned();
    let token = ralphy_daemon::sealed::Secret::PeerToken { id }.path_in(store.path());
    assert!(token.exists());
    std::fs::write(&token, b"RALPHY-SEALED 1\n").unwrap();
    let closed = find_host(store.path(), "svrapp").unwrap();
    assert_eq!(closed.tunnel, host.tunnel);
    let mut printed = Report::text(Vec::new());
    remove(
        &mut linux_keys_host(),
        store.path(),
        &closed,
        Also::Nothing,
        &mut printed,
    )
    .unwrap();
    assert!(!token.exists());
    assert!(!descriptor_file(store.path()).exists());
}
