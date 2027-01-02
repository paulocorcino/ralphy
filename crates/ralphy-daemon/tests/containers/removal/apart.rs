//! The removal of volumes and of networks that no container takes along.

use super::owned::{ended, row};
use super::*;

#[tokio::test]
async fn the_daemon_removes_volumes_and_networks_by_themselves() {
    let mut world = world(0);
    world["containers"] = json!([]);
    let fake = in_world(Fake::new("docker", "1.44"), &world);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let kinds = json!(["containers", "volumes", "networks"]);
    assert_eq!(row(&daemon).await["removes"], kinds);

    let volumes = [volume(&id("a")), volume("shop_data")];
    let networks = [item("network", &id("7"))];
    let both = format!("{},shop_data", id("a"));
    for (kind, target, items) in [
        ("volumes", both, &volumes[..]),
        ("networks", id("7"), &networks[..]),
    ] {
        let verb = format!("engine.{kind}.remove");
        let (_, reply) = daemon.command(&verb, asked(&target, items), None).await;
        crate::golden::check(&verb, reply, &["/started"]);
        let removed = ended(&daemon).await["removed"].clone();
        assert_eq!(removed["target"], kind);
        let gone = removed["removed"].as_array().map(Vec::len);
        assert_eq!(gone, Some(items.len()), "{removed}");
    }
    let lines = audit_lines(&daemon);
    assert_eq!(lines[0]["target"], "2 volumes");
    assert_eq!(lines[0]["volumes"], json!([id("a"), "shop_data"]));
    assert_eq!(lines[1]["target"], id("7"));

    // A name that is not there any more.
    let (_, reply) = daemon
        .get(&plan(DAEMON_ID, "volumes", "shop_data"), None)
        .await;
    assert_eq!(reply["state"], "no-object", "{reply}");
}
