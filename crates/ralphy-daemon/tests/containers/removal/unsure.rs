//! What a reply of a removal says when a read of the engine failed, or its time ended.

use super::*;

#[tokio::test]
async fn volumes_that_could_not_be_looked_for_are_in_the_reply() {
    let mut world = world(0);
    let mut longer = world["volumes"][1].clone();
    longer["Name"] = json!("shop_data_backup");
    world["volumes"][0] = longer;
    world["containers"] = json!([]);
    // The fourth list is the one after the call.
    let fake = Fake::new("podman", "1.40").with("--silent-at", "/volumes=4");
    let fake = in_world(fake, &world);
    let limits = Limits {
        call: Duration::from_secs(3),
        ..Limits::default()
    };
    let daemon = limited(&fake, &limits);
    let list = daemon.containers().await;
    let engine = list.pointer("/daemons/0/engines/0/id").expect("an ID");
    let payload = json!({ "engine": engine, "target": "shop", "items": [volume("shop_data")] });
    let (_, reply) = daemon.command(PROJECT, payload, None).await;
    crate::golden::check("engine.compose.remove--alike-unchecked", reply, &[]);
}

#[tokio::test]
async fn a_container_that_cannot_be_read_is_named_in_each_reply() {
    let bad = format!("/containers/{}/json=500", id("c"));
    let fake = engine(0).with("--status", &bad);
    let fake = fake.with("--says", r#"{"message":"it is broken"}"#);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let (_, reply) = daemon.get(&plan(DAEMON_ID, "project", "shop"), None).await;
    crate::golden::check("api-containers-removal--unread", reply, &[]);

    let items = [item("container", &id("c"))];
    let (_, reply) = daemon.command(PROJECT, asked("shop", &items), None).await;
    crate::golden::check("engine.compose.remove--unread", reply, &[]);
    assert_eq!(changes(&fake), 0);
}
