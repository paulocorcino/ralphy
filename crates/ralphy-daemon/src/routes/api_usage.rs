//! The usage and spend resources: the token-usage ledger with the
//! interactive records, the Spend tab's summary, and this daemon's own
//! contribution that a peer reads.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Json;
use axum::Router;

use super::encode_query_value;
use super::RouterShared;
use crate::peer::join::PeerJoin;
use crate::peer::read_peer_store;
use crate::single_flight::{FlightError, SingleFlight};
use crate::StorePaths;
use crate::{registry, spend, usage};

mod timer;

/// Query for `GET /api/usage`: an optional `since` (RFC3339 UTC) lower bound.
/// Callers MUST URL-encode `+` as `%2B` — axum/`serde_urlencoded` decode a raw
/// `+` as a space, corrupting the `+00:00` offset.
#[derive(serde::Deserialize)]
pub(crate) struct UsageQuery {
    pub(crate) since: Option<String>,
    /// The open project's `owner/repo` slug. OPTIONAL, and its presence is what
    /// turns the fleet dump into the Spend tab's Ledger feed: rows outside the
    /// project leave, and each survivor gains its `unpriced_cause` verdict.
    /// Absent, the response is byte-identical to the pre-#360 one.
    pub(crate) project: Option<String>,
    /// The window, in `/api/spend`'s own vocabulary (`all` | `7d` | `30d` |
    /// `90d`). Read only alongside `project`, and derived through the SAME
    /// helper `spend_route` uses, so the Ledger grid and the Overview's figures
    /// are scoped to one window rather than two that happen to agree.
    pub(crate) period: Option<String>,
}

/// Query for `GET /api/spend`: the open project's `owner/repo` slug. REQUIRED —
/// the view is scoped to one project (PRD #355), so a missing slug is a caller
/// bug, and axum's `Query` extractor refuses it with a `400` before the handler
/// runs. The empty state for "no project open" is the client's, not this route's.
#[derive(serde::Deserialize)]
pub(crate) struct SpendQuery {
    pub(crate) project: String,
    /// The window: `all` (the default) | `7d` | `30d` | `90d`. An unrecognized
    /// value is a REFUSAL, never a silent fallback — see [`spend_route`].
    pub(crate) period: Option<String>,
}

/// `GET /api/usage[?since=<RFC3339 UTC, with `+` encoded as `%2B`>]`: the
/// token-usage ledger's run records PLUS the interactive records scanned from the
/// Claude and Codex stores, as `{ daemon_id, records: [...], interactive: [...] }` (ADR-0033
/// §2/§3). Both read FRESH from disk on every request, same as `/api/repos`.
/// `since` keeps run records whose `ts` is lexically `>=` it and interactive
/// records whose `last_ts` is `>=` it. The interactive scan excludes any session
/// the ledger already owns (its `session_id` in `records`) and writes nothing.
///
/// `project` narrows the folded reading to one project's rows and annotates each
/// survivor with its `unpriced_cause` — the Spend tab's Ledger grid (#360). The
/// verdict is computed HERE rather than in JavaScript because `no_price` (a real
/// model absent from `pricing.toml`) is undecidable without the price table, and
/// PRD #355 fixes that the client computes nothing numeric.
#[expect(
    clippy::too_many_arguments,
    reason = "the route's inputs, ids and query filters, one parameter each"
)]
pub(crate) async fn usage_route(
    inputs: ScanInputs,
    flight: Arc<UsageFlight>,
    join: Arc<PeerJoin>,
    daemon_id: Option<String>,
    since: Option<String>,
    project: Option<String>,
    period: Option<String>,
) -> Response {
    // Refused, never silently widened: a Ledger grid showing all time under a
    // "last 7 days" label is the misread the closed vocabulary exists to
    // prevent — the same stance `spend_route` takes.
    let window = match project.as_deref() {
        None => spend::Window::All,
        Some(_) => match spend::Window::parse(period.as_deref().unwrap_or("all")) {
            Some(window) => window,
            None => return (StatusCode::BAD_REQUEST, "unknown period").into_response(),
        },
    };
    let local =
        match shared_usage_scan(&flight, &inputs, since.clone(), local_usage_contribution).await {
            Ok(local) => with_daemon_id(local, daemon_id),
            Err(error) => return scan_failed(&error),
        };
    let (_, rejected) = read_peer_store(join.peers_dir().to_path_buf()).await;
    let path = since.as_deref().map_or_else(
        || "/api/peer/usage".to_owned(),
        |value| format!("/api/peer/usage?since={}", encode_query_value(value)),
    );
    let peers = join.ask(&path).await;
    let mut fleet = usage::fold_fleet_usage(local, peers, rejected);
    let Some(project) = project else {
        return Json(fleet).into_response();
    };
    usage::scope_to_project(&mut fleet, &project);
    let window_start = window_since(window);
    // `PriceTable::load()` reads files (the disk cache and `pricing.toml`; it never
    // fetches) and the recovery map is a file read — neither may run on the async
    // executor, the same stance `spend_route` takes.
    let annotated = tokio::task::spawn_blocking(move || {
        spend::scope_to_window(
            &mut fleet.records,
            &mut fleet.interactive,
            window_start.as_deref(),
        );
        let recovered = usage::recovered_models(&inputs.usage_dir);
        let prices = ralphy_pricing::PriceTable::load();
        spend::annotate_unpriced(
            &mut fleet.records,
            &mut fleet.interactive,
            &recovered,
            &prices,
        );
        fleet
    })
    .await;
    match annotated {
        Ok(fleet) => Json(fleet).into_response(),
        // Answering `200` with unannotated rows would show an EMPTY unpriced
        // filter — a gap reported as closed is the lie this surface exists to
        // prevent.
        Err(error) => {
            tracing::warn!(%error, "the usage classification failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to classify usage",
            )
                .into_response()
        }
    }
}

/// The RFC3339 lower bound a window means right now. The clock lives HERE, not
/// in the fold, and this is the ONE derivation of it — `/api/spend` and
/// `/api/usage?project=` both call it, so the Overview's figures and the Ledger
/// grid beside them can never be scoped to two different weeks.
///
/// Snapped to the START of a civil day, n-1 days back: "last 7 days" is today
/// plus the six before it — exactly seven whole days. An instant-based
/// `now - 7 days` would instead span EIGHT dates, the first of them a partial
/// day that under-reads against full-day peaks, and would make the activity
/// band's zero-fill emit a column for a day it never seeded.
pub(crate) fn window_since(window: spend::Window) -> Option<String> {
    let days = window.days()?;
    let back = jiff::SignedDuration::from_hours(24 * (i64::from(days) - 1));
    let day = jiff::Timestamp::now()
        .checked_sub(back)
        .ok()?
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date();
    let start = day
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .ok()?
        .timestamp();
    Some(ralphy_time::rfc3339(start, jiff::tz::Offset::UTC))
}

/// `GET /api/spend?project=<owner/repo>&period=<all|7d|30d|90d>`: that project's
/// priced spend summary — the total, the KPI tiles, the deliveries and models
/// grids, the activity band and the unpriced volume (PRD #355, #358, #359). The
/// response is **bounded**: opening the Spend tab must not transfer the ledger,
/// so the deliveries grid is capped and nothing else grows with the row count.
///
/// The clock lives HERE, not in the fold: an unrecognized `period` is refused
/// with `400`, and a recognized one becomes the RFC3339 `since` that both the
/// I/O scoping and `spend::summarize` are given.
///
/// Local only. The fleet-wide view is deliberately deferred (PRD #355, Out of
/// Scope); this reads the same local contribution `/api/usage` builds, and folds
/// it through the shared price table (ADR-0034 D6).
pub(crate) async fn spend_route(
    inputs: ScanInputs,
    flight: Arc<UsageFlight>,
    project: String,
    period: Option<String>,
) -> Response {
    // A silent fallback to `all` would show all-time figures under a window
    // label — exactly the misread this surface exists to prevent.
    let Some(window) = spend::Window::parse(period.as_deref().unwrap_or("all")) else {
        return (StatusCode::BAD_REQUEST, "unknown period").into_response();
    };
    let since = window_since(window);
    // The scan is shared with a usage request in flight and runs on the blocking
    // pool; the price table and the recovery map are file reads too, so the fold
    // runs there as well. Same stance as `repos_route`'s per-repo `git` spawns.
    let contribution =
        match shared_usage_scan(&flight, &inputs, None, local_usage_contribution).await {
            Ok(contribution) => contribution,
            Err(error) => return scan_failed(&error),
        };
    let summary = tokio::task::spawn_blocking(move || {
        // The window is applied by the FOLD alone, deliberately. Pre-filtering
        // the read would scope the I/O too, but `usage::run_records` reads a
        // missing `ts` as `""` and drops the row, while the fold KEEPS a row
        // with no timestamp (`spend::period::in_window`) — so a ts-less ledger
        // line would silently leave the total the moment an operator picked a
        // period. Two filters that disagree about a row is worse than one pass
        // over a file this route already reads whole for `all`.
        let recovered = usage::recovered_models(&inputs.usage_dir);
        let prices = ralphy_pricing::PriceTable::load();
        spend::summarize(&spend::SpendInput {
            records: &contribution.records,
            interactive: &contribution.interactive,
            recovered: &recovered,
            prices: &prices,
            project: &project,
            window,
            since: since.as_deref(),
        })
    })
    .await;
    match summary {
        Ok(summary) => Json(summary).into_response(),
        // A panicked blocking task must not read as an empty project: `$0` and
        // "nothing spent" are exactly the lies this surface exists to avoid.
        Err(error) => {
            tracing::warn!(%error, "the spend fold failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to summarize spend",
            )
                .into_response()
        }
    }
}

pub(crate) async fn usage_local_route(
    inputs: ScanInputs,
    flight: Arc<UsageFlight>,
    daemon_id: Option<String>,
    since: Option<String>,
) -> Response {
    match shared_usage_scan(&flight, &inputs, since, local_usage_contribution).await {
        Ok(local) => Json(with_daemon_id(local, daemon_id)).into_response(),
        Err(error) => scan_failed(&error),
    }
}

/// What a usage scan reads: the ledger, the vendor stores and the repo registry.
#[derive(Debug, Clone)]
pub(crate) struct ScanInputs {
    pub(crate) usage_dir: PathBuf,
    pub(crate) stores: StorePaths,
    pub(crate) registry_path: PathBuf,
    /// The one memo of the daemon: the scans of every `since` read through it.
    pub(crate) memo: Arc<std::sync::Mutex<ralphy_usage_scan::FileMemo>>,
}

/// The scans in flight, keyed by `since`; nothing is kept once a scan ends.
pub(crate) type UsageFlight = SingleFlight<Option<String>, usage::UsageContribution>;

/// The one entry of the usage scan: callers with the same `since` share one scan,
/// and the scan runs on the blocking pool. The contribution has no `daemon_id`;
/// each caller stamps its own with [`with_daemon_id`].
pub(crate) async fn shared_usage_scan<S>(
    flight: &UsageFlight,
    inputs: &ScanInputs,
    since: Option<String>,
    scan: S,
) -> Result<usage::UsageContribution, FlightError>
where
    S: FnOnce(&ScanInputs, Option<&str>) -> usage::UsageContribution + Send + 'static,
{
    let inputs = inputs.clone();
    let key = since.clone();
    flight
        .get(key, move || async move {
            tokio::task::spawn_blocking(move || scan(&inputs, since.as_deref()))
                .await
                .context("the usage scan stopped")
        })
        .await
}

fn with_daemon_id(
    mut contribution: usage::UsageContribution,
    daemon_id: Option<String>,
) -> usage::UsageContribution {
    contribution.daemon_id = daemon_id;
    usage::stamp_rows(&mut contribution);
    contribution
}

fn scan_failed(error: &FlightError) -> Response {
    tracing::warn!("the usage scan failed");
    tracing::debug!(%error, "the usage scan failed");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

pub(crate) fn local_usage_contribution(
    inputs: &ScanInputs,
    since: Option<&str>,
) -> usage::UsageContribution {
    // A registry load error must not fail the page — serve interactive records
    // with no project/actor attribution, like `repos_route` (logged).
    let store = match registry::load_from(&inputs.registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "failed to load repo registry for the usage scan; serving unattributed"
            );
            registry::RegistryStore::default()
        }
    };
    // A scan that panicked left the memo whole: each entry is replaced in one step.
    let mut memo = inputs
        .memo
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    usage::local_contribution_through(&mut memo, &inputs.usage_dir, &inputs.stores, &store, since)
}

/// The usage routes of the workbench, usage and spend, and the hourly usage scan.
pub(crate) fn usage_routes(s: &RouterShared) -> Router {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(timer::run(
            Arc::clone(&s.usage_scan),
            s.scan_inputs(),
            s.shutdown.clone(),
            timer::FIRST,
            timer::EVERY,
        ));
    }
    Router::new()
        .route(
            "/api/usage",
            get({
                let inputs = s.scan_inputs();
                let flight = Arc::clone(&s.usage_scan);
                let daemon_id = s.daemon_id.clone();
                let join = Arc::clone(&s.peer_join);
                move |q: Query<UsageQuery>| {
                    usage_route(
                        inputs,
                        flight,
                        join,
                        daemon_id,
                        q.0.since,
                        q.0.project,
                        q.0.period,
                    )
                }
            }),
        )
        .route(
            "/api/spend",
            get({
                let inputs = s.scan_inputs();
                let flight = Arc::clone(&s.usage_scan);
                move |q: Query<SpendQuery>| {
                    spend_route(inputs.clone(), Arc::clone(&flight), q.0.project, q.0.period)
                }
            }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usage_stamp_keeps_the_utc_rfc3339_form() {
        let stamp = window_since(spend::Window::Week).expect("a bounded window has a start");
        let day = stamp.get(..10).expect("a date prefix");
        assert!(
            day.bytes()
                .enumerate()
                .all(|(i, b)| matches!(i, 4 | 7) == (b == b'-')),
            "{stamp}"
        );
        assert_eq!(stamp.get(10..), Some("T00:00:00+00:00"), "{stamp}");
    }
}
