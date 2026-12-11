//! Request counts and times per route, written as one INFO line a minute.
//! A route is its template (`/api/repos/{slug}`), never the path or the query, so
//! the line holds no value a caller sent (ADR-0072).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::MatchedPath;
use axum::http::Method;
use axum::response::Response;

const MINUTE: Duration = Duration::from_secs(60);
/// Durations kept per route per minute; the count stays exact beyond it.
const KEPT_PER_ROUTE: usize = 1_024;
/// The key of a request no route matched: the UI asset fallback.
const ASSET: &str = "asset";

static RALPHY_STARTED: AtomicU64 = AtomicU64::new(0);

/// Count one child the dispatch path started.
pub(crate) fn count_ralphy_child() {
    RALPHY_STARTED.fetch_add(1, Ordering::Relaxed);
}

#[derive(Default)]
struct Times {
    count: u64,
    max: Duration,
    kept: Vec<Duration>,
}

/// The requests of the minute in progress, by route.
#[derive(Default)]
struct Window {
    routes: BTreeMap<String, Times>,
}

/// The one window of the process: a daemon has one router, and the line is the process's.
static WINDOW: Mutex<Window> = Mutex::new(Window::new());

impl Window {
    const fn new() -> Window {
        Window {
            routes: BTreeMap::new(),
        }
    }

    fn record(&mut self, route: String, took: Duration) {
        let times = self.routes.entry(route).or_default();
        times.count += 1;
        times.max = times.max.max(took);
        if times.kept.len() < KEPT_PER_ROUTE {
            times.kept.push(took);
        }
    }
}

/// A poisoned lock is read through: the window holds only counters.
fn locked() -> MutexGuard<'static, Window> {
    WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn route_key(method: &Method, matched: Option<&str>) -> String {
    matched.map_or_else(
        || ASSET.to_owned(),
        |template| format!("{method} {template}"),
    )
}

fn times_text(route: &str, times: &Times) -> String {
    let mut sorted = times.kept.clone();
    sorted.sort();
    let median = sorted.get(sorted.len().saturating_sub(1) / 2).copied();
    format!(
        "{route} n={} p50={}ms max={}ms",
        times.count,
        median.unwrap_or_default().as_millis(),
        times.max.as_millis()
    )
}

/// The line of one minute, or `None` when no request came, even if children ran.
fn minute_line(window: &Window, git: u64, ralphy: u64) -> Option<String> {
    if window.routes.is_empty() {
        return None;
    }
    let routes: Vec<String> = window
        .routes
        .iter()
        .map(|(route, times)| times_text(route, times))
        .collect();
    Some(format!(
        "requests in the last minute: {}; children: git={git} ralphy={ralphy}",
        routes.join("; ")
    ))
}

/// Times each request that passed the guard, under its route template.
pub(crate) async fn count_layer(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let matched = req
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str);
    let key = route_key(req.method(), matched);
    let started = Instant::now();
    let resp = next.run(req).await;
    locked().record(key, started.elapsed());
    resp
}

fn children_now() -> (u64, u64) {
    (
        ralphy_git_read::spawned(),
        RALPHY_STARTED.load(Ordering::Relaxed),
    )
}

/// Starts the minute task when a runtime runs.
pub(crate) fn start(shutdown: &tokio::sync::watch::Receiver<bool>) {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(log_every_minute(shutdown.clone()));
    }
}

/// Writes the line of each minute until the daemon shuts down.
async fn log_every_minute(mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let mut tick = tokio::time::interval(MINUTE);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    tick.tick().await;
    let mut before = children_now();
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = tick.tick() => {
                let now = children_now();
                let taken = std::mem::take(&mut *locked());
                let line = minute_line(
                    &taken,
                    now.0.saturating_sub(before.0),
                    now.1.saturating_sub(before.1),
                );
                if let Some(line) = line {
                    tracing::info!(target: "ralphy_daemon::route_counts", "{line}");
                }
                before = now;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use tower::ServiceExt;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_minute_line_holds_count_median_and_max_per_route() {
        let mut window = Window::default();
        for took in [100, 900, 200] {
            window.record("GET /api/repos".to_owned(), ms(took));
        }
        let line = minute_line(&window, 0, 0).expect("a request came");
        assert!(
            line.contains("GET /api/repos n=3 p50=200ms max=900ms"),
            "{line}"
        );
    }

    #[test]
    fn the_minute_line_holds_the_children_started_in_the_minute() {
        let mut window = Window::default();
        window.record("GET /api/repos".to_owned(), ms(1));
        let line = minute_line(&window, 2, 1).expect("a request came");
        assert!(line.ends_with("children: git=2 ralphy=1"), "{line}");
    }

    #[test]
    fn no_line_is_written_for_a_minute_with_no_request() {
        assert_eq!(minute_line(&Window::default(), 5, 3), None);
    }

    #[tokio::test]
    async fn the_line_names_the_route_template_and_no_value() {
        let app = axum::Router::new()
            .route("/api/usage", get(|| async { "ok" }))
            .route("/api/repos/{slug}", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(count_layer));
        for uri in ["/api/usage?since=2026-01-01", "/api/repos/secret-slug"] {
            let req = Request::get(uri).body(Body::empty()).unwrap();
            app.clone().oneshot(req).await.unwrap();
        }
        let line = minute_line(&locked(), 0, 0).expect("requests came");
        assert!(line.contains("GET /api/usage n=1"), "{line}");
        assert!(line.contains("GET /api/repos/{slug} n=1"), "{line}");
        assert!(
            !line.contains("2026-01-01") && !line.contains("secret-slug"),
            "{line}"
        );
    }
}
