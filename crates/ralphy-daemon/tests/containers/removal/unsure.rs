//! What a reply of a removal says when a read of the engine failed, or its time ended.

use super::*;

/// Limits where a removal has 5 s, and 3.5 s of them for its turn.
fn hasty() -> Limits {
    Limits {
        longest_operation: Duration::from_millis(5_000),
        after_stop: Duration::from_millis(1_500),
        ..Limits::default()
    }
}

#[tokio::test]
async fn the_wait_for_a_turn_is_part_of_the_time_of_a_removal() {
    let mut world = world(1_500);
    let mut slow = world["containers"][0].clone();
    slow["Id"] = json!(id("d"));
    slow["Names"] = json!(["/slow"]);
    slow["StopMs"] = json!(4_000);
    slow["Inspect"]["Config"]["StopTimeout"] = json!(5);
    world["containers"] = json!([world["containers"][0], slow]);
    let fake = in_world(Fake::new("docker", "1.44"), &world);
    let daemon = limited(&fake, &hasty());
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    let remove = async |letter: &str| {
        let payload = asked(&id(letter), &[item("container", &id(letter))]);
        daemon.command(CONTAINER, payload, None).await.1
    };
    let then = async {
        wait_until("the first one stops it", || fake.count(&stop) == 1).await;
        remove("d").await
    };
    let (one, two) = tokio::join!(remove("c"), then);
    assert_eq!(
        one["removed"],
        json!([item("container", &id("c"))]),
        "{one}"
    );
    // Its stop takes less than 5 s, but more than what the wait left of them.
    assert_eq!(
        two["unknown"],
        json!([item("container", &id("d"))]),
        "{two}"
    );
}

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
