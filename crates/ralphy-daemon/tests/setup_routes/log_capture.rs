use std::sync::{Mutex, OnceLock};

use super::*;

/// The text the log received.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("a test lock").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

/// The one global log of this process: the blocking pool's threads log here
/// too. Tests that share a process share it, which only adds lines.
fn captured_log() -> &'static Written {
    static LOG: OnceLock<Written> = OnceLock::new();
    LOG.get_or_init(|| {
        let written = Written::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(written.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("the one log of this process");
        written
    })
}

fn log_text(written: &Written) -> String {
    String::from_utf8_lossy(&written.0.lock().expect("a test lock")).into_owned()
}

#[tokio::test(flavor = "current_thread")]
async fn the_setup_routes_never_log_the_code() {
    let written = captured_log();
    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let wrong = daemon
        .send("POST", "/api/setup/code", "code=0123456789abcdef", None)
        .await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let cookie = daemon.trade().await;
    let finish = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(finish.status(), StatusCode::OK);

    let log = log_text(written);
    assert!(
        log.contains("first-run setup"),
        "the log holds the setup lines, so it was captured"
    );
    // The assertions name no code: a failure must not print the secret.
    assert!(!log.contains(&code), "the log holds the setup code");
    assert!(
        !log.contains("0123456789abcdef"),
        "the log holds the wrong code"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn no_log_line_holds_the_setup_page() {
    let written = captured_log();
    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let link = format!("http://127.0.0.1:7257/#setup={code}");
    let page = setup::write_link_page(daemon.store.path(), &link).expect("write the page");
    let status = daemon.send("GET", "/api/setup/status", "", None).await;
    assert_eq!(status.status(), StatusCode::OK);
    let dismissed = daemon.send("POST", "/api/setup/dismiss", "", None).await;
    assert_eq!(dismissed.status(), StatusCode::OK);
    assert!(!page.exists(), "the dismiss deletes the page");

    let log = log_text(written);
    assert!(
        log.contains("first-run setup was dismissed"),
        "the log holds the setup lines, so it was captured"
    );
    // The assertions name no code or link: a failure must not print the secret.
    assert!(!log.contains(&code), "the log holds the setup code");
    assert!(!log.contains("#setup="), "the log holds the setup link");
}
