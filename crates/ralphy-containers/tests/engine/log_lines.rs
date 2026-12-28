//! `bollard` writes each answer to the `log` crate at debug level. A daemon that
//! runs with `RUST_LOG=debug` must not write one to its log.

use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};
use ralphy_containers::{EngineKind, Limits};

use crate::Fake;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Lines;

impl Log for Lines {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        let mut lines = LINES.lock().expect("no test panics with the lock");
        lines.push(record.args().to_string());
    }

    fn flush(&self) {}
}

#[tokio::test]
async fn no_log_line_holds_a_value_of_an_answer() {
    log::set_logger(&Lines).expect("no other test sets a logger");
    log::set_max_level(LevelFilter::Trace);
    log::info!("the logger works");

    let fake = Fake::new("docker", "1.44");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    engine
        .containers(EngineKind::DockerLinux)
        .await
        .expect("the fake has a list");
    let detail = engine
        .detail(EngineKind::DockerLinux, &"a".repeat(64))
        .await;
    detail.expect("the fake has the container");

    let lines = LINES.lock().expect("no test panics with the lock").clone();
    assert!(lines.iter().any(|line| line == "the logger works"));
    let leaked = lines.iter().find(|line| line.contains("forbidden"));
    assert_eq!(leaked, None);
}
