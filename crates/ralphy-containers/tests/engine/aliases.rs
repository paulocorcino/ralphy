//! The aliases of the neighbors of a container.

use serde_json::json;

use crate::origin::origin;

#[tokio::test]
async fn a_neighbors_aliases_come_from_its_inspect() {
    let db = format!("containers_{}_json.json", "b".repeat(64));
    let inspected = json!({
        "Id": "b".repeat(64),
        "NetworkSettings": { "Networks": {
            "shop_default": { "Aliases": ["shop-db-1", "db", "postgres"] },
        } },
    });
    let answer = origin(&[(&db, Some(inspected))]).await;

    let neighbor = &answer["networks"][1]["neighbors"][0];
    assert_eq!(neighbor["name"], "shop-db-1", "{answer}");
    assert_eq!(neighbor["aliases"], json!(["db", "postgres", "shop-db-1"]));
    // One with no inspect keeps what the list says.
    let admin = &answer["networks"][0]["neighbors"][0];
    assert_eq!(admin["aliases"], json!([]), "{answer}");
}
