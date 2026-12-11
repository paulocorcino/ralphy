//! One row, classified once. Recovery, pricing and the unpriced-cause verdict
//! are decided HERE, and every projection the document carries — the meter, the
//! gap, the deliveries grid, the KPIs, the models grid, the activity band — reads
//! the same [`Priced`] slice.
//!
//! That single pass is the point: six folds each re-deriving "which model was
//! this, and did it price" is six chances for the delivery column and the
//! project total to disagree about the same line.

use ralphy_pricing::{PriceTable, TokenCounts};

use super::period::in_window;
use super::{field, interactive_tokens, ledger_tokens, SpendInput, UNKNOWN_MODEL};

/// Which engine spent a LEDGER row's tokens, after recovery — the ONE
/// implementation of that rule, so the Overview's fold and the Ledger grid's
/// annotator can never resolve the same line to different models (ADR-0053 D2:
/// the ledger is never rewritten; the repair is a projection).
pub(crate) fn recover_ledger_model<'a>(
    recorded: Option<&'a str>,
    session: Option<&str>,
    recovered: &'a std::collections::BTreeMap<String, String>,
) -> Option<&'a str> {
    match (recorded.unwrap_or(UNKNOWN_MODEL), session) {
        (UNKNOWN_MODEL | "", Some(id)) => recovered.get(id).map(String::as_str),
        (UNKNOWN_MODEL | "", None) => None,
        (model, _) => Some(model),
    }
}

/// The same rule for an INTERACTIVE record, whose scan writes the model directly
/// and falls back to the recovery map keyed on its `session_id`.
pub(crate) fn recover_interactive_model<'a>(
    recorded: Option<&'a str>,
    session: Option<&str>,
    recovered: &'a std::collections::BTreeMap<String, String>,
) -> Option<&'a str> {
    recorded
        .filter(|m| !m.is_empty() && *m != UNKNOWN_MODEL)
        .or_else(|| session.and_then(|id| recovered.get(id).map(String::as_str)))
}

/// Did this row price, and if not, why not — the ONE implementation of the
/// verdict. Every surface that splits priced from unpriced volume (the Overview's
/// gap, the Ledger grid's `unpriced_cause` annotation) calls this, because two
/// implementations of "did this line price" is exactly how they come to disagree
/// about the same row.
///
/// `model` is the model AFTER recovery, of the row's `agent`; `session` is the
/// row's non-empty `session_id`, which is what separates a gap that can still be
/// closed from one that never will (ADR-0053 D4).
pub(crate) fn price(
    agent: &str,
    model: Option<&str>,
    session: Option<&str>,
    tokens: &TokenCounts,
    prices: &PriceTable,
) -> (Option<f64>, Option<&'static str>) {
    // A zero-token line carries no spend and no signal — pricing it would force
    // a spurious floor marker for nothing.
    if tokens.total() == 0 {
        return (None, None);
    }
    match model {
        Some(model) => match prices.cost_usd(ralphy_pricing::price_key(agent, model), tokens) {
            Some(cost) => (Some(cost), None),
            None => (None, Some("no_price")),
        },
        // Unrecovered: the line never said which engine spent these tokens. With
        // a session id a vendor store can still name it; without one, no key to
        // any store exists.
        None if session.is_some() => (None, Some("recoverable")),
        None => (None, Some("lost")),
    }
}

/// Where a row's spend came from — the distinction the overhead lines rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// A ledger phase line for one issue. `0` is the run-level `consolidate`
    /// line, which is real spend but never a delivery.
    Ledger { issue: u64 },
    /// An interactive session (ADR-0033): project-level overhead, never a row in
    /// the deliveries grid.
    Interactive,
}

/// One row of usage after classification.
pub(crate) struct Priced<'a> {
    pub source: Source,
    /// The runner's phase outcome (`done`, `timeout`, …); empty for interactive.
    pub outcome: &'a str,
    /// The row's phase (`plan` | `execute` | `consolidate`); empty for
    /// interactive. An `execute` line is one attempt.
    pub phase: &'a str,
    /// The run folder stamp the ledger line names; `None` for a line written
    /// before it did, and for interactive.
    pub run_id: Option<&'a str>,
    /// The model AFTER recovery, or `None` when no engine could be named for
    /// this row's tokens.
    pub model: Option<&'a str>,
    /// The UTC civil date the row buckets into (`2026-07-30`), or empty when it
    /// carried no timestamp at all.
    pub date: &'a str,
    pub tokens: TokenCounts,
    /// The row's cost, or `None` when its volume could not be priced.
    pub usd: Option<f64>,
    /// `recoverable` | `no_price` | `lost` when [`Self::usd`] is `None` and the
    /// row carried volume; `None` when the row priced or carried nothing.
    pub cause: Option<&'static str>,
    /// This row's counts are a FLOOR, not the bill (ADR-0043 D10) — a vendor
    /// that hides part of its usage. Carried PER ROW, not only per project, so
    /// every figure the row lands in inherits the caveat: a delivery, a model
    /// row and a band day are each as much a lower bound as the total is.
    pub lower_bound: bool,
}

impl Priced<'_> {
    /// Does this row make the figure it lands in a lower bound? Either it
    /// carried volume nobody could price, or the vendor only counted part of it.
    pub(crate) fn floors(&self) -> bool {
        self.cause.is_some() || self.lower_bound
    }
}

impl Priced<'_> {
    /// Is this row a delivery's spend? `issue: 0` is the run-level consolidate
    /// line and interactive is project overhead — neither bought an issue.
    pub(crate) fn issue(&self) -> Option<u64> {
        match self.source {
            Source::Ledger { issue } if issue > 0 => Some(issue),
            Source::Ledger { .. } | Source::Interactive => None,
        }
    }
}

/// What one pass over the input produced: the classified rows, plus the two
/// floor signals that belong to no row's arithmetic.
pub(crate) struct Classified<'a> {
    pub rows: Vec<Priced<'a>>,
    /// Interactive sessions whose vendor keeps no token count anywhere.
    pub unmetered_sessions: u64,
    /// A `lower_bound` record was seen: the counts are a floor, not the bill
    /// (ADR-0043 D10), however well every model priced.
    pub lower_bound: bool,
}

/// Classify every row of the open project that falls inside the window.
pub(crate) fn classify<'a>(input: &SpendInput<'a>) -> Classified<'a> {
    let mut out = Classified {
        rows: Vec::new(),
        unmetered_sessions: 0,
        lower_bound: false,
    };

    for object in input
        .records
        .iter()
        .filter_map(serde_json::Value::as_object)
    {
        if let Some(row) = ledger_row(object, input) {
            out.rows.push(row);
        }
    }

    for object in input
        .interactive
        .iter()
        .filter_map(serde_json::Value::as_object)
    {
        match interactive_row(object, input) {
            InteractiveRow::Skip => {}
            InteractiveRow::Unmetered => out.unmetered_sessions += 1,
            InteractiveRow::Row(row) => {
                out.lower_bound |= row.lower_bound;
                out.rows.push(row);
            }
        }
    }

    out
}

type Object = serde_json::Map<String, serde_json::Value>;

/// One ledger line of the open project inside the window, priced.
fn ledger_row<'a>(object: &'a Object, input: &SpendInput<'a>) -> Option<Priced<'a>> {
    if field(object, "project") != Some(input.project) {
        return None;
    }
    let ts = field(object, "ts");
    if !in_window(ts, input.since) {
        return None;
    }
    let tokens = ledger_tokens(object);
    let session = field(object, "session_id").filter(|id| !id.is_empty());
    let model = recover_ledger_model(field(object, "model"), session, input.recovered);
    let agent = field(object, "agent").unwrap_or("");
    let (usd, cause) = price(agent, model, session, &tokens, input.prices);
    Some(Priced {
        source: Source::Ledger {
            issue: object
                .get("issue")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
        },
        outcome: field(object, "outcome").unwrap_or(""),
        phase: field(object, "phase").unwrap_or(""),
        run_id: field(object, "run_id").filter(|id| !id.is_empty()),
        model,
        date: civil_date(ts),
        tokens,
        usd,
        cause,
        lower_bound: false,
    })
}

/// What one interactive record adds to the classification.
enum InteractiveRow<'a> {
    /// Another project's record, or one outside the window.
    Skip,
    /// A session of the window whose vendor keeps no token count.
    Unmetered,
    Row(Priced<'a>),
}

/// One interactive record, classified.
fn interactive_row<'a>(object: &'a Object, input: &SpendInput<'a>) -> InteractiveRow<'a> {
    if field(object, "project") != Some(input.project) {
        return InteractiveRow::Skip;
    }
    // A session's window membership is its MOST RECENT activity, falling
    // back to when it started; a record with neither is kept, matching
    // `usage.rs`'s best-effort stance on the scan's data.
    let seen = field(object, "last_ts").or_else(|| field(object, "first_ts"));
    if !in_window(seen, input.since) {
        return InteractiveRow::Skip;
    }
    let Some(tokens) = interactive_tokens(object) else {
        // The vendor keeps no count at all — unavailable, never zero.
        return InteractiveRow::Unmetered;
    };
    let lower_bound = object
        .get("lower_bound")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    // An interactive record always carries its `session_id`, so an
    // unpriceable one is never *lost* — that property falls out of
    // `session.is_some()` rather than needing a rule of its own.
    let session = field(object, "session_id").filter(|id| !id.is_empty());
    let model = recover_interactive_model(field(object, "model"), session, input.recovered);
    let agent = field(object, "agent").unwrap_or("");
    let (usd, cause) = price(agent, model, session, &tokens, input.prices);
    InteractiveRow::Row(Priced {
        source: Source::Interactive,
        outcome: "",
        phase: "",
        run_id: None,
        model,
        date: civil_date(seen),
        tokens,
        usd,
        cause,
        lower_bound,
    })
}

/// The UTC civil date an RFC3339 timestamp falls on — its first 10 characters,
/// because the ledger writes `ralphy_time::rfc3339` in UTC and the scan's
/// timestamps share that shape. An absent or short value buckets nowhere.
fn civil_date(ts: Option<&str>) -> &str {
    match ts {
        Some(ts) => ts.get(..10).unwrap_or(""),
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spend::fixtures::{table, table_of, InteractiveRow, OPUS, PROJECT};
    use crate::spend::Window;

    /// The shared verdict, arm by arm. The `None`-model pair is the one that
    /// MOVED when `classify`'s two matches collapsed into this function
    /// (interactive used to answer `recoverable` with no session at all), so
    /// both directions are pinned here rather than left to a comment.
    #[test]
    fn the_pricing_verdict_splits_on_the_session_id() {
        let prices = table();
        let volume = TokenCounts {
            input: 1_000_000,
            output: 0,
            cache_read: 0,
            cache_creation: 0,
        };

        assert_eq!(
            price("claude", Some(OPUS), Some("s1"), &volume, &prices),
            (Some(15.0), None)
        );
        assert_eq!(
            price("claude", Some("big-pickle"), Some("s1"), &volume, &prices).1,
            Some("no_price"),
            "a REAL model the table lacks is one pricing.toml entry away"
        );
        assert_eq!(
            price("claude", None, Some("s1"), &volume, &prices).1,
            Some("recoverable"),
            "a session id is a key a vendor store can still be read with"
        );
        assert_eq!(
            price("claude", None, None, &volume, &prices).1,
            Some("lost"),
            "no model AND no session: no key to any store exists"
        );
        // A zero-token line carries no spend and no gap, so it must not force a
        // floor marker — for either kind of row.
        assert_eq!(
            price("claude", None, None, &TokenCounts::default(), &prices),
            (None, None)
        );
    }

    /// Only an Antigravity id loses its effort suffix before the lookup: the
    /// id of another vendor may end in `-high` and name another model.
    #[test]
    fn only_an_antigravity_id_prices_at_its_base_row() {
        let volume = TokenCounts {
            input: 1_000_000,
            ..TokenCounts::default()
        };
        let flash = table_of(&["gemini-3.8-flash"]);
        let low = "gemini-3.8-flash-low";
        assert_eq!(
            price("antigravity", Some(low), Some("s1"), &volume, &flash),
            (Some(15.0), None)
        );
        let gpt = table_of(&["gpt-5.5"]);
        assert_eq!(
            price("codex", Some("gpt-5.5-high"), Some("s1"), &volume, &gpt).1,
            Some("no_price")
        );
    }

    /// Recovery resolves identically for both callers of these helpers — the
    /// duplication the shared verdict alone did not remove.
    #[test]
    fn recovery_names_an_unknown_models_engine_from_the_map() {
        let map = std::collections::BTreeMap::from([("s1".to_owned(), OPUS.to_owned())]);

        assert_eq!(recover_ledger_model(Some(OPUS), None, &map), Some(OPUS));
        assert_eq!(
            recover_ledger_model(Some("unknown"), Some("s1"), &map),
            Some(OPUS)
        );
        assert_eq!(
            recover_ledger_model(Some("unknown"), Some("s9"), &map),
            None
        );
        assert_eq!(recover_ledger_model(Some(""), None, &map), None);
        assert_eq!(recover_ledger_model(None, Some("s1"), &map), Some(OPUS));

        assert_eq!(
            recover_interactive_model(Some(OPUS), None, &map),
            Some(OPUS)
        );
        assert_eq!(
            recover_interactive_model(Some("unknown"), Some("s1"), &map),
            Some(OPUS)
        );
        assert_eq!(recover_interactive_model(Some(""), Some("s9"), &map), None);
    }

    fn classify_interactive(records: &[serde_json::Value]) -> Classified<'_> {
        static PRICES: std::sync::OnceLock<PriceTable> = std::sync::OnceLock::new();
        static RECOVERED: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        classify(&SpendInput {
            records: &[],
            interactive: records,
            recovered: &RECOVERED,
            prices: PRICES.get_or_init(table),
            project: PROJECT,
            window: Window::Week,
            since: Some(SINCE),
        })
    }

    const SINCE: &str = "2026-07-15T00:00:00+00:00";

    /// A session record with no `last_ts` is placed by its `first_ts`.
    #[test]
    fn a_session_known_only_by_its_start_before_the_window_is_out() {
        let mut record = InteractiveRow {
            first_ts: "2026-07-01T00:00:00+00:00",
            tokens: Some((1_000_000, 0)),
            ..Default::default()
        }
        .json();
        record
            .as_object_mut()
            .expect("a fixture row is an object")
            .remove("last_ts");
        let records = [record];
        assert!(classify_interactive(&records).rows.is_empty());
    }

    /// A session that keeps no count is counted as unmetered only when it is
    /// inside the window.
    #[test]
    fn an_unmetered_session_outside_the_window_is_not_counted() {
        let records = [InteractiveRow {
            first_ts: "2026-07-01T00:00:00+00:00",
            last_ts: "2026-07-02T00:00:00+00:00",
            tokens: None,
            ..Default::default()
        }
        .json()];
        assert_eq!(classify_interactive(&records).unmetered_sessions, 0);
    }

    #[test]
    fn a_ledger_ts_with_nanoseconds_falls_in_its_utc_day() {
        assert_eq!(
            civil_date(Some("2026-11-26T23:59:59.999999999+00:00")),
            "2026-11-26"
        );
    }
}
