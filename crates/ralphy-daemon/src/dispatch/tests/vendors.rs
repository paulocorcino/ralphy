//! The vendor names: the CLI flag of each agent, and none in the workbench.

use super::*;

/// The ADR-0040 canary: `from_query` (what the workbench sends IN) and
/// `agent_flag` (what the CLI receives OUT) are hand-maintained in two places,
/// so a vendor added to one and not the other silently refuses a launch.
#[test]
fn agent_flag_round_trips_through_from_query() {
    for a in Agent::ALL {
        assert_eq!(
            Agent::from_query(agent_flag(a)),
            Some(a),
            "{a:?}'s CLI flag does not parse back through from_query"
        );
    }
}

/// The workbench's vendor list used to be hand-maintained in THREE places in
/// `app.ts` and nothing compiled it — Kimi shipped missing from all three
/// (issue #228). Issue #304 removed the list: the menu renders from
/// `GET /api/agents`, whose digits an exhaustive match owns (`roster.rs`).
/// So the pin INVERTED — `app.ts` must hold NO vendor enumeration, and the
/// guarantee that every adapter reaches the menu lives in `roster.rs`.
// pin: the workbench takes its vendors from the roster, never a list of its own —
// a list that matches the roster today behaves the same; only the source shows it.
#[test]
fn app_js_holds_no_vendor_list() {
    let js = include_str!("../../../assets/ui/app.ts");
    // The roster and its read live in the Alpine store `projects` (#621).
    let store = include_str!("../../../assets/ui/wb-projects-store.ts");
    let reads = include_str!("../../../assets/ui/wb-projects-reads.ts");
    let api_js = include_str!("../../../assets/ui/wb-api.ts");

    // Non-vacuous first: the store reads the roster route, which the route
    // list of `wb-api.ts` declares.
    assert!(
        reads.contains("apiFetch(\"GET /api/agents\"") && api_js.contains("\"GET /api/agents\": "),
        "the store `projects` must render the menu from the daemon's roster endpoint"
    );

    // The `agents` binding survives (the run dialog's pickers bind it) but it
    // is now filled from the roster, so its literal must be EMPTY. Anchored on
    // the leading space so `planAgents: [` cannot satisfy it, and required to
    // be UNIQUE — a second, populated `agents: [ … ]` further down would
    // otherwise leave this first (empty) one answering for it.
    assert_eq!(
        store.matches(" agents: [").count(),
        1,
        "the store `projects` must declare exactly one `agents: [` literal"
    );
    let (_, rest) = store
        .split_once(" agents: [")
        .expect("the store `projects` no longer declares `agents: [`");
    let (agents, _) = rest
        .split_once(']')
        .expect("the store's `agents: [` is never closed");
    assert!(
        agents.trim().is_empty(),
        "the store's `agents:` must stay an empty literal; found: {agents:?}"
    );

    // The accelerator map keyed by vendor is gone; digits come from the rows.
    assert!(
        !js.contains("const map = { Digit1"),
        "app.ts still maps accelerator digits to vendors"
    );

    // No launchable vendor is named in `app.ts` — except `claude`, the run
    // dialog's default value (a default naming one vendor is not an
    // enumeration; it is the CLI's own default). Checked
    // QUOTE-AGNOSTICALLY: `app.ts` is full of template literals and single
    // quotes, so pinning only `"codex"` would wave `'codex'` and `` `codex` ``
    // straight through — the reintroduced list would look exactly like that.
    let named_non_default_vendors = |source: &str| {
        Agent::ALL
            .into_iter()
            .map(agent_flag)
            .filter(|flag| *flag != "claude")
            .filter(|flag| {
                ['"', '\'', '`']
                    .into_iter()
                    .any(|quote| source.contains(&format!("{quote}{flag}{quote}")))
            })
            .collect::<Vec<_>>()
    };
    assert!(
        named_non_default_vendors(js).is_empty(),
        "app.ts must hold no non-default vendor names"
    );
    assert!(
        named_non_default_vendors(store).is_empty() && named_non_default_vendors(reads).is_empty(),
        "the store `projects` must hold no non-default vendor names"
    );
    assert_eq!(
        named_non_default_vendors(r#"agents: [{ id: "codex" }]"#),
        ["codex"],
        "the vendor-list guard must reject a populated production roster"
    );
    assert!(
        !js.contains(r#"kind: "claude""#) && !js.contains(r#"Digit1: "claude""#),
        "app.ts still routes a console launch through a hardcoded vendor"
    );
}
