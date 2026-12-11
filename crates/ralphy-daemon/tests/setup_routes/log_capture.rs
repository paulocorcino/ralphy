use std::sync::Mutex;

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

#[tokio::test(flavor = "current_thread")]
async fn the_setup_routes_never_log_the_code() {
    // Global, so the blocking pool's threads log here too; nextest gives this
    // test its own process.
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the one log of this process");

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

    let log = String::from_utf8_lossy(&written.0.lock().expect("a test lock")).into_owned();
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
