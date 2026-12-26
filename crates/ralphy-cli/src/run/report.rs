//! Final-run reporting: the closing side of a run — the ADR-0006 panel assembly and
//! print, the ADR-0019 `run finished` boundary event, the ADR-0008 knowledge
//! consolidation trigger, and the small pure helpers (`outcome_of`, `empty_queue_scope`)
//! the orchestrator consults on the exit paths. All read a finished `QueueReport` (or
//! the run's tallies); none participate in run-config wiring (that lives in
//! [`super::wiring`]).

use ralphy_core::{git, BranchMode, StopReason, Workspace};
use tracing::warn;

use super::summary::RunSummary;
use crate::{pricing, ui};

/// Knowledge consolidation trigger: a non-dry run that finished (`run_ok`) and left
/// loose per-issue notes folds them into KNOWLEDGE.md, so the curated cache the next
/// run reads (prompt.execute.md reads KNOWLEDGE.md first) stays current without a
/// manual `consolidate` step. Everything lives under the gitignored `.ralphy/`, so
/// there is nothing to commit and the panel's "clean run" report stays accurate. The
/// caller runs this AFTER the presenter finalize and BEFORE the notifier/sink
/// shutdown so it surfaces as a first-class lifecycle event in both surfaces: the
/// `info!`/`warn!` here decode to `RunEvents` the console presenter renders
/// (timestamp + 📚) and the live Telegram card folds (a 📚 line during, a footer
/// segment after). A failed session is a warning, never a run failure — the run
/// already succeeded and the notes stay loose for a later retry. `ANTHROPIC_API_KEY`
/// was already cleared up front. The session runs on the run's own executor
/// `agent` (docs/adr/0031) — not a hardwired Claude — so a Kimi/Codex/OpenCode run
/// never reaches for `claude`. The caller's
/// `Consolidator` names the model and effort. 30-minute wall like the command.
///
/// Returns the consolidation invocation's token [`ralphy_core::Usage`] (issue #269) — default
/// (zero) when the pass did not run or failed. The pass is a real vendor call, so
/// on success its tokens are recorded to the ledger as a run-level `consolidate`
/// phase (`ledger::append_run_phase`, issue `0`) — so the project total counts it —
/// and returned for the caller to fold into this run's total and footer. This is
/// run overhead, not issue work, so it never touches any per-issue rollup.
pub(crate) fn maybe_consolidate_knowledge(
    consolidator: crate::Consolidator<'_>,
    run_ok: bool,
    dry_run: bool,
    ws: &Workspace,
    stamp: &str,
) -> ralphy_core::Usage {
    if !run_ok || dry_run {
        return ralphy_core::Usage::default();
    }
    let notes = ralphy_core::knowledge::loose_notes(ws);
    if notes.is_empty() {
        return ralphy_core::Usage::default();
    }
    ralphy_core::emit::knowledge_consolidating(u64::try_from(notes.len()).unwrap_or(u64::MAX));
    let run_dir = ws.run_dir(stamp);
    match crate::run_consolidation(consolidator, ws, &run_dir, 30, &notes) {
        Ok((archived, usage)) => {
            ralphy_core::emit::knowledge_consolidated(u64::try_from(archived).unwrap_or(u64::MAX));
            // Record the invocation as a run-level ledger line (best-effort, and a
            // no-op on a zero-token usage) using the same git identity the runner's
            // per-issue lines carry (ADR-0008 D7).
            let repo = ws.repo_root();
            ralphy_core::ledger::append_run_phase(
                &git::project_slug(repo),
                &git::user_email(repo).unwrap_or_default(),
                &git::user_name(repo).unwrap_or_default(),
                consolidator.agent.cli_name(),
                "consolidate",
                &usage,
                Some(stamp),
            );
            usage
        }
        Err(e) => {
            warn!(error = %e, "knowledge consolidation failed — notes kept loose for retry");
            ralphy_core::Usage::default()
        }
    }
}

/// Emit the ADR-0019 `run finished` boundary event off the run's [`RunSummary`] —
/// the SAME fold the final panel prints, so the event's tallies and the console's
/// can never disagree. Carries the four bucket counts, the per-issue rollup, the
/// run-usage token split, and the wall-clock `duration_s` anchored on `run_start`.
pub(crate) fn emit_run_finished(
    summary: &RunSummary,
    run_usage: &ralphy_core::Usage,
    run_start: std::time::Instant,
) {
    ralphy_core::emit::run_finished(
        summary.outcome,
        summary.done,
        summary.skipped,
        summary.total,
        summary.blocked,
        summary.hitl,
        &summary.issues_json(),
        run_usage,
        run_start.elapsed().as_secs(),
    );
}

/// Emit the ADR-0019 `run finished` boundary event for the EMPTY-QUEUE border (#222):
/// the `no_work` outcome, every count at 0, no usage. Separate from
/// [`emit_run_finished`] because that one maps a `StopReason` off a real
/// `QueueReport` — an empty run has none, and threading a synthetic one through
/// `finalize_run` would also trigger `maybe_consolidate_knowledge`, i.e. spawn a paid
/// consolidation session on a run that did no work.
pub(crate) fn emit_run_finished_no_work(run_start: std::time::Instant) {
    ralphy_core::emit::run_finished(
        "no_work",
        0,
        0,
        0,
        0,
        0,
        "",
        &ralphy_core::Usage::default(),
        run_start.elapsed().as_secs(),
    );
}

/// Assemble and print the final run panel (ADR-0006/-0008): read the
/// done/blocked/skipped/hitl triad off the run's [`RunSummary`] (the same fold
/// `run.finished` publishes), map the stop reason and branch mode into their panel
/// shapes, compute the run + project token totals and their read-time USD (ADR-0008
/// D8/D11, priced per model), and hand the assembled `PanelData` to the presenter.
/// Consumes `report` (its branch/commits/undo fields move into the panel).
// A composition-root assembler: it gathers the many read-time inputs of the footer
// (report, summary, both USD sources) into one PanelData.
#[expect(
    clippy::too_many_arguments,
    reason = "the arguments are the separate read-time inputs of the footer"
)]
pub(crate) fn render_final_panel(
    presenter: &ui::PresenterHandle,
    report: ralphy_core::QueueReport,
    summary: &RunSummary,
    branch_mode: BranchMode,
    dry_run: bool,
    repo_root: &std::path::Path,
    consolidate_usage: &ralphy_core::Usage,
    agents: &pricing::RunAgents,
) {
    let panel_stop = report.stop.map(|s| match s {
        StopReason::Deadline => ui::PanelStop::Deadline,
        StopReason::NonGreen { number, outcome } => ui::PanelStop::NonGreen {
            number,
            outcome: format!("{outcome:?}"),
        },
        StopReason::StopBefore { number } => ui::PanelStop::StopBefore { number },
        StopReason::Limit { number, reset } => ui::PanelStop::Limit {
            number,
            reset: reset.map(|r| r.text),
        },
        StopReason::Stopped { number } => ui::PanelStop::Stopped { number },
    });

    let panel_mode = match branch_mode {
        BranchMode::New => ui::PanelBranchMode::New,
        BranchMode::Current => ui::PanelBranchMode::Current,
    };

    // Token-usage footer figures (ADR-0008 D11): the run total off this run's
    // accumulated usage, and the project's cumulative balance read from the ledger.
    let slug = git::project_slug(repo_root);
    // The run total folds in the end-of-run consolidation pass (run overhead, not
    // issue work) so the run figure reports total vendor spend; the project total
    // already includes it via the ledger line written in `maybe_consolidate_knowledge`
    // (issue #269).
    let mut run_usage = report.run_usage.clone();
    run_usage.add_tokens(consolidate_usage);
    let project_usage = ralphy_core::ledger::project_total(&slug);

    // Read-time USD (ADR-0008 D8), priced per model and summed; USD never enters
    // the ledger, so re-pricing the table re-prices history.
    let price_table = footer_price_table(agents, &report.run_usage_by_model, consolidate_usage);
    let usd = price_footer(
        &price_table,
        agents,
        &report.run_usage_by_model,
        consolidate_usage,
        &ralphy_core::read_project_rows(&slug),
    );
    let (run_usd, run_partial) = usd.run;
    let (project_usd, project_partial) = usd.project;
    let consolidate_usd = usd.consolidate;
    let consolidate_breakdown = (consolidate_usage.total() > 0).then(|| ralphy_core::Usage {
        model: None,
        ..consolidate_usage.clone()
    });

    let data = ui::PanelData {
        branch: report.branch,
        orig_branch: report.orig_branch,
        done: summary.done,
        blocked: summary.blocked,
        skipped: summary.skipped,
        hitl: summary.hitl,
        review_only: summary.review_only_issues.clone(),
        commits: report.commits,
        stop: panel_stop,
        branch_mode: panel_mode,
        dry_run,
        undo_tag: report.undo_tag,
        // The footer meter reads only the four numeric fields; clear `model`
        // (USD is priced separately per model above) to keep display identical.
        run_breakdown: ralphy_core::Usage {
            model: None,
            ..run_usage.clone()
        },
        project_breakdown: ralphy_core::Usage {
            model: None,
            ..project_usage.clone()
        },
        project_id: slug,
        run_usd,
        project_usd,
        run_usd_partial: run_partial,
        project_usd_partial: project_partial,
        consolidate_breakdown,
        consolidate_usd,
    };
    presenter.print_panel(&data);
}

/// The price table of the footer. A run that met a model with no price asks
/// for the catalog once, after its work, and loads the table again
/// (ADR-0034 D6).
fn footer_price_table(
    agents: &pricing::RunAgents,
    run_split: &std::collections::BTreeMap<String, ralphy_core::Usage>,
    consolidate: &ralphy_core::Usage,
) -> pricing::PriceTable {
    let table = pricing::PriceTable::load();
    let Some(cache_path) = pricing::pricing_cache_file() else {
        return table;
    };
    let consolidate_model = consolidate
        .model
        .as_deref()
        .filter(|_| consolidate.total() > 0);
    let models = run_split
        .keys()
        .map(String::as_str)
        .chain(consolidate_model)
        .map(|model| agents.key(model));
    let opts = pricing::fetch::RefreshOpts {
        url: pricing::fetch::DEFAULT_MODELS_DEV_URL,
        cache_path: &cache_path,
        ttl: pricing::fetch::CACHE_TTL,
        force: false,
        offline: pricing::fetch::pricing_offline_env() || pricing::pricing_offline_from_file(),
    };
    if pricing::fetch::refresh_for_unpriced(&table, models, &opts) {
        return pricing::PriceTable::load();
    }
    table
}

/// The footer's read-time USD, each model id keyed by the agent that ran it.
struct FooterUsd {
    run: (Option<f64>, bool),
    consolidate: Option<f64>,
    project: (Option<f64>, bool),
}

/// Price the run total (the consolidation pass folded in under its own model), the
/// consolidation segment alone, and the project total (each ledger row keyed by its
/// own agent).
fn price_footer(
    table: &pricing::PriceTable,
    agents: &pricing::RunAgents,
    run_split: &std::collections::BTreeMap<String, ralphy_core::Usage>,
    consolidate: &ralphy_core::Usage,
    project_rows: &[ralphy_core::UsageRow],
) -> FooterUsd {
    let mut run_by_model = run_split.clone();
    let mut consolidate_usd = None;
    if consolidate.total() > 0 {
        let model = consolidate
            .model
            .clone()
            .unwrap_or_else(|| "unknown".into());
        run_by_model
            .entry(model.clone())
            .or_default()
            .add_tokens(consolidate);
        let alone = std::collections::BTreeMap::from([(model, consolidate.clone())]);
        consolidate_usd = table.cost_usd_by_model(&agents.counts_by_key(&alone)).0;
    }
    let mut project_by_key: std::collections::BTreeMap<String, ralphy_core::Usage> =
        std::collections::BTreeMap::new();
    for row in project_rows {
        let key = ralphy_pricing::price_key(&row.agent, &row.model);
        project_by_key
            .entry(key.to_owned())
            .or_default()
            .add_tokens(&row.tokens);
    }
    FooterUsd {
        run: table.cost_usd_by_model(&agents.counts_by_key(&run_by_model)),
        consolidate: consolidate_usd,
        project: table.cost_usd_by_model(&pricing::counts_by_model(&project_by_key)),
    }
}

/// Map a queue's [`StopReason`] to the `run.finished` `outcome` label (ADR-0019).
/// `None` (the whole queue was worked) is `completed`; a usage-limit stop has no
/// `outcome` value in the contract enum, so it collapses to `non_green` — a
/// usage-limit stop is a non-clean completion (docs/events.md `run.finished`).
///
/// `stopped` is its OWN value rather than collapsing into `non_green` (as the
/// usage limit does) because it is the one outcome no consumer can infer from
/// the run: nothing about the queue, the tree or the agent explains it. A new
/// enum value is additive under docs/events.md evolution rule 2.
pub(crate) fn outcome_of(stop: Option<&StopReason>) -> &'static str {
    match stop {
        None => "completed",
        Some(StopReason::NonGreen { .. } | StopReason::Limit { .. }) => "non_green",
        Some(StopReason::Deadline) => "deadline",
        Some(StopReason::StopBefore { .. }) => "stop_before",
        Some(StopReason::Stopped { .. }) => "stopped",
    }
}

/// Build the human-readable scope phrase for the "No open issues for …" notice.
/// An explicit `--issues` selection or `--only-issue` names the numbers; a label
/// queue names the labels and, when an assignee filter is active, appends
/// `assigned to <login>` so the empty notice reveals the filter (ADR-0021,
/// criterion 7). `--only-issue`/`--issues` bypass the filter, so `assignee` is
/// only ever appended on the labels path.
pub(crate) fn empty_queue_scope(
    issues: &[u64],
    only_issue: Option<u64>,
    labels: &[String],
    assignee: Option<&str>,
) -> String {
    if !issues.is_empty() {
        let list = issues
            .iter()
            .map(|n| format!("#{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        return format!("issues [{list}]");
    }
    if let Some(n) = only_issue {
        format!("issue #{n}")
    } else {
        let base = format!("labels [{}]", labels.join(", "));
        match assignee {
            Some(a) => format!("{base} assigned to {a}"),
            None => base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ralphy_core::Outcome;

    const AGY_ID: &str = "gemini-3.8-flash-low";

    fn million(model: &str) -> ralphy_core::Usage {
        ralphy_core::Usage {
            input: 1_000_000,
            model: Some(model.into()),
            ..Default::default()
        }
    }

    fn floor_flash() -> f64 {
        let counts = ralphy_pricing::TokenCounts {
            input: 1_000_000,
            ..Default::default()
        };
        pricing::PriceTable::defaults()
            .cost_usd("gemini-3.8-flash", &counts)
            .expect("the floor prices gemini-3.8-flash")
    }

    fn agy_footer(consolidate: &ralphy_core::Usage, rows: &[ralphy_core::UsageRow]) -> FooterUsd {
        let split = std::collections::BTreeMap::from([(AGY_ID.to_owned(), million(AGY_ID))]);
        let agents = pricing::RunAgents::new("antigravity", "antigravity");
        price_footer(
            &pricing::PriceTable::defaults(),
            &agents,
            &split,
            consolidate,
            rows,
        )
    }

    fn row(agent: &str, model: &str) -> ralphy_core::UsageRow {
        ralphy_core::UsageRow {
            project: String::new(),
            actor_email: String::new(),
            actor_name: String::new(),
            ralphy_version: String::new(),
            issue: 1,
            phase: "execute".into(),
            agent: agent.into(),
            model: model.into(),
            session_id: None,
            run_id: None,
            outcome: String::new(),
            tokens: million(model),
            ts: String::new(),
        }
    }

    #[test]
    fn the_run_total_prices_an_agy_id_by_its_base_id() {
        let usd = agy_footer(&ralphy_core::Usage::default(), &[]);
        let (run, partial) = usd.run;
        assert!(
            (run.expect("priced") - floor_flash()).abs() < 1e-9,
            "{run:?}"
        );
        assert!(!partial);
    }

    #[test]
    fn the_consolidation_segment_prices_an_agy_id_by_its_base_id() {
        let usd = agy_footer(&million(AGY_ID), &[]);
        let segment = usd.consolidate.expect("the segment is priced");
        assert!((segment - floor_flash()).abs() < 1e-9, "{segment}");
        assert!(!usd.run.1, "the run total is not partial either");
    }

    #[test]
    fn the_project_total_keys_each_ledger_row_by_its_agent() {
        let agy = agy_footer(
            &ralphy_core::Usage::default(),
            &[row("antigravity", AGY_ID)],
        );
        let (usd, partial) = agy.project;
        assert!(
            (usd.expect("priced") - floor_flash()).abs() < 1e-9,
            "{usd:?}"
        );
        assert!(!partial);

        let claude = agy_footer(&ralphy_core::Usage::default(), &[row("claude", AGY_ID)]);
        assert_eq!(claude.project, (None, true), "a claude row keeps its id");
    }

    #[test]
    fn outcome_of_maps_every_stop_reason() {
        assert_eq!(outcome_of(None), "completed");
        assert_eq!(
            outcome_of(Some(&StopReason::NonGreen {
                number: 1,
                outcome: Outcome::Stuck,
            })),
            "non_green"
        );
        assert_eq!(outcome_of(Some(&StopReason::Deadline)), "deadline");
        assert_eq!(
            outcome_of(Some(&StopReason::StopBefore { number: 2 })),
            "stop_before"
        );
        // A usage-limit stop has no `outcome` value in the contract enum, so it
        // collapses to non_green (a non-clean completion).
        assert_eq!(
            outcome_of(Some(&StopReason::Limit {
                number: 3,
                reset: Some(ralphy_core::ResetAt {
                    text: "14:30".into(),
                    at: None,
                }),
            })),
            "non_green"
        );
    }

    #[test]
    fn empty_queue_scope_names_the_filter() {
        // Active filter on a label queue names the assignee.
        let scope = empty_queue_scope(&[], None, &["ready-for-agent".to_owned()], Some("@me"));
        assert!(scope.contains("@me"), "scope must name the filter: {scope}");
        assert!(scope.contains("assigned to"), "got: {scope}");

        // No filter omits the "assigned to" phrase.
        let scope = empty_queue_scope(&[], None, &["ready-for-agent".to_owned()], None);
        assert!(
            !scope.contains("assigned to"),
            "unfiltered scope must not mention an assignee: {scope}"
        );

        // Explicit selections never carry the filter phrase.
        let scope = empty_queue_scope(&[5, 3], None, &[], None);
        assert_eq!(scope, "issues [#5, #3]");
        let scope = empty_queue_scope(&[], Some(7), &["ready-for-agent".to_owned()], None);
        assert_eq!(scope, "issue #7");
    }
}
