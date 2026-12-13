//! The setup link page in the store goes when the setup ends through a route.

use super::*;

/// The page the daemon writes for the link of its pending setup.
fn write_page(daemon: &Daemon) -> std::path::PathBuf {
    let link = format!("http://127.0.0.1:7257/#setup={}", daemon.code());
    setup::write_link_page(daemon.store.path(), &link).expect("write the setup link page")
}

#[tokio::test]
async fn the_setup_page_is_gone_after_the_setup_ends() {
    let dismissed = Daemon::new(Policy::Localhost);
    let page = write_page(&dismissed);
    assert!(page.exists(), "the page is written");
    let resp = dismissed.send("POST", "/api/setup/dismiss", "", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(!page.exists(), "the dismiss deletes the page");

    let finished = Daemon::new(Policy::Localhost);
    let page = write_page(&finished);
    let cookie = finished.trade().await;
    let resp = finished
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(!page.exists(), "the finish deletes the page");
}
