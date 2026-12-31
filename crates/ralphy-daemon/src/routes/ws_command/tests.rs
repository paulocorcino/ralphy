use super::*;

fn reply(id: u64, status: &str) -> Vec<u8> {
    protocol::encode(&Frame::Command(Command {
        id,
        verb: "run".to_owned(),
        payload: serde_json::json!({ "status": status }),
    }))
}

#[test]
fn only_the_exit_or_error_of_the_same_command_ends_a_peer_relay() {
    assert!(is_terminal_reply(&reply(3, "exited"), 3));
    assert!(is_terminal_reply(&reply(3, "error"), 3));
    assert!(
        !is_terminal_reply(&reply(4, "exited"), 3),
        "the exit of another command"
    );
    assert!(!is_terminal_reply(&reply(4, "error"), 3));
    assert!(!is_terminal_reply(&reply(3, "spawned"), 3));
    assert!(!is_terminal_reply(&reply(3, "output"), 3));
    assert!(!is_terminal_reply(&[0xFF, 0x00], 3), "undecodable bytes");
}

fn ctx(dir: &Path) -> CommandCtx {
    CommandCtx {
        registry_path: dir.join("registry.json"),
        peers_dir: dir.join("peers"),
        daemon_id: Some("here".to_owned()),
        sessions: Arc::new(session::SessionManager::new()),
        containers: crate::containers::Containers::new(
            dir,
            ralphy_containers::EngineSearch::default(),
        ),
        secret_ok: true,
        bound_port: 0,
        cloud_storage: None,
        cloud_now: peer::cloud_sender::SendNow::default(),
        host_updates: crate::update_job::UpdateJobs::of(dir, tokio::sync::broadcast::channel(1).0),
    }
}

fn nobody() -> SocketAudit {
    SocketAudit::of(Arc::new(crate::audit::Audit::in_dir(None)), None)
}

fn command(verb: &str) -> Command {
    Command {
        id: 7,
        verb: verb.to_owned(),
        payload: serde_json::json!({ "repo": "demo", "agent": "claude" }),
    }
}

/// The runtime of this test has one worker. It drops the lock only when the
/// switch, which waits for that lock, leaves the worker free.
#[tokio::test]
async fn a_switch_waits_for_daemon_toml_off_the_async_worker() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let ctx = ctx(dir.path());
    for (verb, field) in [
        ("quota.enable", "enabled"),
        ("containers.enable", "enabled"),
        ("consoles.survey", "on"),
        ("consoles.automatic-sleep", "on"),
        ("consoles.automatic-start", "on"),
    ] {
        let mut cmd = command(verb);
        cmd.payload = serde_json::json!({ field: false });
        let held = crate::identity::lock_table(&dir.path().join("daemon.toml")).expect("the lock");
        let who = nobody();
        let release = async { drop(held) };
        let (answer, ()) = tokio::join!(biased; answer_one(&ctx, &cmd, &who), release);
        let Answer::Reply(reply) = answer else {
            panic!("{verb} has one reply");
        };
        assert_eq!(reply["status"], "ok", "{verb}: {reply}");
    }
}

#[tokio::test]
async fn a_spawn_verb_is_answered_as_a_stream() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let answer = answer_one(&ctx(dir.path()), &command("run"), &nobody()).await;
    assert!(
        matches!(answer, Answer::Stream(dispatch::Verb::Run)),
        "{answer:?}"
    );
    let entries = std::fs::read_dir(dir.path())
        .expect("the temp dir reads")
        .count();
    assert_eq!(entries, 0, "nothing was written or spawned");
}

#[tokio::test]
async fn an_unknown_verb_is_answered_with_one_error_reply() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let answer = answer_one(&ctx(dir.path()), &command("no.such.verb"), &nobody()).await;
    match answer {
        Answer::Reply(reply) => assert_eq!(
            reply,
            serde_json::json!({ "status": "error", "message": "unknown verb" })
        ),
        Answer::Stream(verb) => panic!("streamed {verb:?}"),
    }
}

// ADR-0084 D2: the scroll probe is not a registry verb, so a build without
// the feature answers it as any name it does not know.
#[cfg(not(feature = "scroll-probe"))]
#[tokio::test]
async fn a_build_without_the_probe_answers_unknown_verb() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let mut cmd = command("probe.scroll");
    cmd.payload = serde_json::json!({ "records": [] });
    match answer_one(&ctx(dir.path()), &cmd, &nobody()).await {
        Answer::Reply(reply) => assert_eq!(
            reply,
            serde_json::json!({ "status": "error", "message": "unknown verb" })
        ),
        Answer::Stream(verb) => panic!("streamed {verb:?}"),
    }
}

// ADR-0084 D1: a release, a release candidate and CI never build the probe.
#[test]
fn no_workflow_turns_on_the_scroll_probe() {
    let workflows = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut read = 0;
    for entry in std::fs::read_dir(&workflows).expect("the workflows folder reads") {
        let path = entry.expect("a workflow entry").path();
        let text = std::fs::read_to_string(&path).expect("a workflow reads");
        assert!(
            !text.contains("scroll-probe"),
            "{} names the scroll probe",
            path.display()
        );
        read += 1;
    }
    assert!(read > 0, "no workflow was read");
}

/// A registry with the repo `demo` at `repo`, beside `dir`.
fn registered(dir: &Path, repo: &Path) -> CommandCtx {
    let ctx = ctx(dir);
    let mut store = registry::RegistryStore::default();
    store.upsert("demo", &repo.to_string_lossy());
    registry::save_to(&store, &ctx.registry_path).expect("the registry is saved");
    ctx
}

// ADR-0089 D3: the verb makes a token for the files of the repo, and ends it.
#[tokio::test]
async fn file_preview_makes_a_token_for_the_repo_and_ends_it() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let repo = tempfile::tempdir().expect("a temp dir is writable");
    let ctx = registered(dir.path(), repo.path());
    let mut cmd = command("file.preview");
    cmd.payload = serde_json::json!({ "repo": "demo" });
    let Answer::Reply(reply) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("the verb streamed");
    };
    assert_eq!(reply["status"], "ok", "{reply}");
    let token = reply["token"].as_str().expect("a token").to_owned();
    let now = std::time::Instant::now();
    assert_eq!(
        crate::preview::PREVIEWS.scope_of(&token, now),
        Some(crate::preview::Scope::Local(repo.path().to_path_buf()))
    );

    cmd.payload = serde_json::json!({ "repo": "demo", "revoke": token });
    let Answer::Reply(reply) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("the verb streamed");
    };
    assert_eq!(reply, serde_json::json!({ "status": "ok" }));
    assert_eq!(crate::preview::PREVIEWS.scope_of(&token, now), None);

    // A repo this daemon does not know gets no token.
    cmd.payload = serde_json::json!({ "repo": "nope" });
    let Answer::Reply(reply) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("the verb streamed");
    };
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply.get("token"), None, "{reply}");
}

// ADR-0089, amendment 2026-11-23: for a repo of a peer, the token is made
// here and names the peer, and nothing is relayed.
#[tokio::test]
async fn file_preview_of_a_peer_repo_makes_a_local_token_for_the_peer() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let ctx = ctx(dir.path());
    let peer = peer::PeerDescriptor {
        daemon_id: "01J9ZQ0000000000000000PEER".to_owned(),
        name: "peer".to_owned(),
        avatar: "x".to_owned(),
        address: "127.0.0.1".to_owned(),
        port: 1,
        environment: "WSL: Ubuntu".to_owned(),
        os: String::new(),
        token: "peer-token".to_owned(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    peer::write_descriptor(dir.path(), &peer).expect("the peer is announced");
    let mut cmd = command("file.preview");
    cmd.payload =
        serde_json::json!({ "repo": "01J9ZQ0000000000000000PEER/demo", "checkout": "wt" });
    let Answer::Reply(reply) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("the verb streamed");
    };
    assert_eq!(reply["status"], "ok", "{reply}");
    let token = reply["token"].as_str().expect("a token");
    let scope = crate::preview::PREVIEWS.scope_of(token, std::time::Instant::now());
    let expected = crate::preview::Scope::Peer {
        peer: Box::new(peer),
        slug: "demo".to_owned(),
        checkout: Some("wt".to_owned()),
    };
    assert_eq!(scope, Some(expected));
}

// ADR-0036, amendment of 2026-12-29: a machine changes no host.
#[tokio::test]
async fn a_bearer_uses_no_host_verb() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let mut machine = nobody();
    machine.actor = crate::audit::Actor::Bearer;
    // A Spawn verb is first: without the refusal it fails here, before a verb that runs a command.
    let names = [
        "host.check",
        "host.add",
        "host.install",
        "host.remove",
        "host.update",
        "host.update.stop",
        "host.aliases",
        "host.key",
        "host.trust",
    ];
    let family = dispatch::Verb::ALL.iter().filter(|verb| verb.is_host());
    assert_eq!(names.len(), family.count());
    for name in names {
        match answer_one(&ctx(dir.path()), &command(name), &machine).await {
            Answer::Reply(reply) => {
                assert_eq!(reply["failure"]["code"], "hosts-operator-only", "{name}");
            }
            Answer::Stream(verb) => panic!("streamed {verb:?}"),
        }
    }
}

#[tokio::test]
async fn an_update_names_one_host_with_a_tunnel() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let ctx = ctx(dir.path());
    for (verb, payload, code) in [
        (
            "host.update",
            serde_json::json!({}),
            "host-update-bad-target",
        ),
        (
            "host.update",
            serde_json::json!({"hosts": ["unknown"]}),
            "host-update-bad-target",
        ),
        (
            "host.update",
            serde_json::json!({"agree": "no-job"}),
            "host-update-not-open",
        ),
        (
            "host.update.stop",
            serde_json::json!({"job": "no-job"}),
            "host-update-not-open",
        ),
    ] {
        let mut cmd = command(verb);
        cmd.payload = payload;
        match answer_one(&ctx, &cmd, &nobody()).await {
            Answer::Reply(reply) => assert_eq!(reply["failure"]["code"], code, "{verb}"),
            Answer::Stream(verb) => panic!("streamed {verb:?}"),
        }
    }
}

#[tokio::test]
async fn an_update_starts_and_stops_with_one_reply_each() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let host = crate::update_job::tests::host();
    peer::write_descriptor(dir.path(), &host).expect("the descriptor");
    let mut ctx = ctx(dir.path());
    ctx.host_updates = crate::update_job::tests::that_ask(dir.path());
    let mut cmd = command("host.update");
    let mut away = host.clone();
    (away.daemon_id, away.tunnel) = ("no-tunnel".to_owned(), None);
    peer::write_descriptor(dir.path(), &away).expect("the descriptor");
    // Two hosts are Update all. A build from source has nothing to take for this computer.
    for payload in [
        serde_json::json!({"hosts": [away.daemon_id]}),
        serde_json::json!({"hosts": [host.daemon_id, host.daemon_id]}),
        serde_json::json!({"hosts": [host.daemon_id], "all": true, "this": true}),
    ] {
        cmd.payload = payload;
        match answer_one(&ctx, &cmd, &nobody()).await {
            Answer::Reply(reply) => {
                assert_eq!(reply["failure"]["code"], "host-update-bad-target");
            }
            Answer::Stream(verb) => panic!("streamed {verb:?}"),
        }
    }
    let mut updates_all = command("host.update");
    let both = serde_json::json!({"hosts": [host.daemon_id, host.daemon_id], "all": true});
    updates_all.payload = both;
    let other = tempfile::tempdir().expect("a temp dir is writable");
    let jobs = std::mem::replace(
        &mut ctx.host_updates,
        crate::update_job::tests::that_ask(other.path()),
    );
    let Answer::Reply(all) = answer_one(&ctx, &updates_all, &nobody()).await else {
        panic!("a stream");
    };
    assert_eq!(all["status"], "spawned", "{all}");
    ctx.host_updates = jobs;
    cmd.payload = serde_json::json!({"hosts": [host.daemon_id]});
    let Answer::Reply(started) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("a stream");
    };
    let mut cmd = command("host.update.stop");
    cmd.payload = serde_json::json!({ "job": started["job"] });
    let Answer::Reply(stopped) = answer_one(&ctx, &cmd, &nobody()).await else {
        panic!("a stream");
    };
    crate::tests::golden::check("host.update", started, &["/job"]);
    crate::tests::golden::check("host.update.stop", stopped, &[]);
}
