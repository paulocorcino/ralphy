//! The detached Resources page, at its own route.

use super::*;

#[tokio::test]
async fn the_resources_popup_route_serves_its_page() {
    let resp = get("/resources").await;
    assert_eq!(resp.status(), StatusCode::OK, "GET /resources");
    assert_eq!(
        resp.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    assert_eq!(
        body_text(resp).await,
        DETACHED_RESOURCES_HTML,
        "/resources serves the detached Resources page"
    );
    let resp = get("/detached-resources.html").await;
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "the page's file name is not a URL"
    );
}
