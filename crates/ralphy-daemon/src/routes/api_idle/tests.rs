use std::collections::HashSet;

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

use super::*;
use crate::auto_sleep::tests::finished_console;
use crate::desk::{DeskRecord, DeskStore};

/// The status and the body of one request to `routes`.
async fn ask(routes: &Router, method: &str, path: &str, body: &str) -> (u16, serde_json::Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .expect("a request");
    let response = routes.clone().oneshot(request).await.expect("an answer");
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// With the trigger off, the operator lists the idle consoles and ends them.
#[tokio::test(flavor = "multi_thread")]
async fn the_operator_ends_the_idle_consoles_of_the_list() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = finished_console(dir.path()).await;
    let desk = dir.path().join("desk.toml");
    let window = DeskRecord {
        id: "rec-1".to_owned(),
        console_name: Some("fincal #1".to_owned()),
        ..DeskRecord::default()
    };
    let store = DeskStore {
        windows: vec![window],
        ..DeskStore::default()
    };
    crate::desk::save_to(&store, &desk).expect("a desk");
    let routes = |always_on: Option<&'static [&'static str]>| {
        let look = move || -> BoxFuture<'static, Option<Look>> {
            Box::pin(async move {
                Some(Look {
                    always_on: always_on?.iter().map(|r| (*r).to_owned()).collect(),
                    open_requests: HashSet::new(),
                })
            })
        };
        idle_routes(Arc::clone(&console.manager), desk.clone(), look)
    };
    let (list, end) = ("/api/sessions/idle", "/api/sessions/idle/deactivate");
    let request = |id: u64, listed_at: u64| format!(r#"{{"ids":[{id}],"listed_at":{listed_at}}}"#);
    let this = request(console.id, u64::MAX);
    let kept = serde_json::json!({ "deactivated": 0, "stayed": 1 });

    let (status, _) = ask(&routes(None), "POST", end, &this).await;
    assert_eq!(status, 500, "a desk that is not read ends nothing");

    let held = routes(Some(&["rec-1"]));
    let (_, body) = ask(&held, "GET", list, "").await;
    assert_eq!(
        (&body["idle"], &body["awake"]),
        (&serde_json::json!([]), &1.into())
    );
    let (_, reply) = ask(&held, "POST", end, &this).await;
    assert_eq!(reply, kept);

    let free = routes(Some(&[]));
    let (_, shown) = ask(&free, "GET", list, "").await;
    assert_eq!(shown["idle"][0]["id"], console.id);
    let listed_at = shown["listed_at"].as_u64().expect("the time of the list");
    crate::tests::golden::check("api-sessions-idle", shown, &["/idle/0/id", "/listed_at"]);
    let another = request(console.id + 1, listed_at);
    let (_, reply) = ask(&free, "POST", end, &another).await;
    assert_eq!(reply, kept, "only the consoles of the list");
    let long = format!("{}{this}", " ".repeat(LISTED_MAX_BYTES));
    assert_eq!(ask(&free, "POST", end, &long).await.0, 413);
    assert!(console.runs());

    let (_, reply) = ask(&free, "POST", end, &request(console.id, listed_at)).await;
    crate::tests::golden::check("api-sessions-idle-deactivate", reply, &[]);
    assert!(!console.runs());
    assert_eq!(
        console.manager.idle_end("rec-1"),
        None,
        "no idle time ended it"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_has_minutes_and_a_name_with_no_desk_record() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = finished_console(dir.path()).await;
    let look = Look {
        always_on: std::collections::BTreeSet::new(),
        open_requests: HashSet::new(),
    };
    let later = SystemTime::now() + std::time::Duration::from_mins(90);
    let now = idle_now(&console.manager, &look, later);
    let row = &list_body(&now, &HashMap::new())["idle"][0];
    assert_eq!(
        (&row["idle_minutes"], &row["name"]),
        (&90.into(), &"owner/r".into())
    );
}
