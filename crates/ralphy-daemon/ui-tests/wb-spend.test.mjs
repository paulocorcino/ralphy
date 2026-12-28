// Unit tests for assets/ui/wb-spend.ts — imports the real module with no DOM.
// This file lives OUTSIDE assets/ui on purpose: lib.rs embeds all of
// assets/ui into the daemon binary via include_dir!, so a test there would ship.
//
// The Rust side pins this module's SOURCE TEXT (usage.rs); text pins survive an
// inverted condition. These are the behavioural half — every assertion below
// reds against a plausibly-broken implementation, which is the point of having
// both.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inLocale } from "./browser-locale.mjs";
import { WBSpend } from "../assets/ui/wb-spend.ts";

// The fold keeps no state, so one import serves every test.
const WB = WBSpend;

// One ledger row in the shape `/api/usage?project=` serves.
function row(over = {}) {
  return {
    project: "acme/widget",
    issue: 251,
    phase: "execute",
    agent: "claude",
    model: "claude-opus-4-8",
    outcome: "done",
    actor_name: "dev",
    ralphy_version: "0.0.0",
    ts: "2026-07-30T12:00:00+00:00",
    tokens: { input: 10, output: 1, cache_read: 2, cache_creation: 3 },
    ...over,
  };
}

function ledger(over = {}) {
  return WB.ledger({ project: "acme/widget", records: [], interactive: [], ...over });
}

test("a ledger row maps every column, with the four counts RAW", () => {
  const [r] = ledger({ records: [row()] }).rows;
  assert.equal(r.kind, "ledger");
  assert.equal(r.issue, "#251");
  assert.equal(r.actor, "dev");
  assert.equal(r.version, "0.0.0");
  assert.equal(r.when, "2026-07-30T12:00:00+00:00");
  // Unabbreviated and unrounded: the daemon's `k`/`M` vocabulary is a SUMMARY
  // one, and the grid exists for the detailed read.
  assert.deepEqual(r.tokens, {
    input: "10",
    cache_read: "2",
    cache_creation: "3",
    output: "1",
  });
});

test("an interactive row reads `—` for the four fields it has no counterpart for", () => {
  const [r] = ledger({
    interactive: [
      {
        project: "acme/widget",
        agent: "cursor",
        model: "composer-2.5",
        session_id: "i1",
        tokens: null,
        last_ts: "2026-07-30T11:00:00+00:00",
        unpriced_cause: "unmetered",
      },
    ],
  }).rows;
  assert.equal(r.kind, "interactive");
  assert.deepEqual([r.issue, r.phase, r.outcome, r.version], ["—", "—", "—", "—"]);
  assert.equal(r.when, "2026-07-30T11:00:00+00:00");
  // `tokens: null` is "the vendor keeps no count anywhere" (ADR-0042 D11) and
  // must never render as `0`, which would claim a measurement nobody made.
  assert.deepEqual(Object.values(r.tokens), ["—", "—", "—", "—"]);
  assert.equal(r.unpriced, "unmetered");
});

test("a lower_bound row marks EVERY count and says so in words (ADR-0043 D10)", () => {
  const [floor] = ledger({ records: [row({ lower_bound: true })] }).rows;
  assert.deepEqual(Object.values(floor.tokens), ["≥ 10", "≥ 2", "≥ 3", "≥ 1"]);
  assert.equal(floor.boundNote, " (lower bound)");
  assert.equal(floor.lowerBound, true);

  // The negative control — this is what reds if the condition is inverted, and
  // it is exactly what the Rust source pin cannot see.
  const [exact] = ledger({ records: [row()] }).rows;
  assert.deepEqual(Object.values(exact.tokens), ["10", "2", "3", "1"]);
  assert.equal(exact.boundNote, "");
  assert.equal(ledger({ records: [row()] }).anyLowerBound, false);
  assert.equal(ledger({ records: [row({ lower_bound: true })] }).anyLowerBound, true);
});

test("the unpriced filter keeps rows with a cause and only those", () => {
  const records = [
    row({ issue: 1 }),
    row({ issue: 2, unpriced_cause: "recoverable" }),
    row({ issue: 3, unpriced_cause: "no_price" }),
  ];
  assert.equal(ledger({ records }).rows.length, 3);
  const only = ledger({ records, unpricedOnly: true });
  assert.deepEqual(
    only.rows.map((r) => r.unpriced),
    ["recoverable", "no_price"],
  );
  assert.equal(only.unpricedOnly, true);
  // A row that priced carries the EMPTY string, never a cause word — the
  // absence is the "this one is fine" answer.
  assert.equal(ledger({ records }).rows[0].unpriced, "");
});

test("the cap keeps the MOST RECENT rows, not the first ones written", () => {
  // The ledger is served oldest-first, so slicing the head would cap a busy
  // project to its very first phase lines and hide everything recent.
  const records = Array.from({ length: WB.LEDGER_CAP + 3 }, (_, i) => row({ issue: i }));
  const view = ledger({ records });
  assert.equal(view.rows.length, WB.LEDGER_CAP);
  assert.equal(view.truncated, 3);
  assert.equal(view.rows[0].issue, "#3", "the three oldest rows are the ones dropped");
  assert.equal(view.rows.at(-1).issue, `#${WB.LEDGER_CAP + 2}`);
  // An interactive record is appended after the run records, so head-slicing
  // would make a capped project show none at all.
  const withSession = ledger({
    records,
    interactive: [{ project: "acme/widget", agent: "claude", session_id: "i1", tokens: null }],
  });
  assert.ok(
    withSession.rows.some((r) => r.kind === "interactive"),
    "the interactive session must survive the cap",
  );
});

test("a peer's rows are counted, so the pane can name what the Overview omits", () => {
  const records = [
    row({ issue: 1, daemon_id: "local" }),
    row({ issue: 2, daemon_id: "peer" }),
  ];
  // `/api/spend` is local only (PRD #355, Out of Scope), so a peer row is in
  // this grid and in NONE of the Overview's figures.
  assert.equal(ledger({ records, daemonId: "local" }).peers, 1);
  // With no daemon id known, nothing is claimed rather than everything guessed.
  assert.equal(ledger({ records }).peers, 0);
  assert.equal(ledger({ records: [row({ daemon_id: "local" })], daemonId: "local" }).peers, 0);
});

test("the pane's states are named, and the peer banner survives every one", () => {
  const missing = [{ daemon_id: "p", environment: "WSL", why: "connecting" }];
  assert.equal(WB.ledger({ missing }).kind, WB.EMPTY);
  assert.equal(WB.ledger({ missing }).missing.length, 1, "reachable with no project open");
  assert.equal(WB.ledger({ project: "a/b", loading: true, missing }).kind, WB.LOADING);
  assert.equal(WB.ledger({ project: "a/b", error: "boom", missing }).missing.length, 1);
  assert.equal(WB.ledger({ project: "a/b", error: "boom" }).message, "boom");
  // Every ledger field has a column, except the project: every row is the open
  // project's, and the pane head names it. Their order on screen is layout.
  assert.deepEqual(
    WB.LEDGER_COLUMNS.map((c) => c.key).toSorted(),
    [
      "kind",
      "issue",
      "phase",
      "agent",
      "model",
      "outcome",
      "actor",
      "version",
      "when",
      "input",
      "cache_read",
      "cache_creation",
      "output",
    ].toSorted(),
  );
});

test("the floor note says in words why the total is only a floor", () => {
  const unpriced = { tokens: 1_200_000, share: 0.12 };
  assert.equal(WB.floorNote({ floor: false }, unpriced), "", "no floor, no note");
  assert.equal(
    WB.floorNote({ floor: true }, unpriced),
    "The real cost can be higher. 1.2M tokens (12.0%) could not be priced.",
  );
  assert.equal(
    WB.floorNote({ floor: true }, { ...unpriced, unmetered_sessions: 2 }),
    "The real cost can be higher. 1.2M tokens (12.0%) could not be priced. " +
      "Some sessions have no token count.",
  );
  assert.equal(
    WB.floorNote({ floor: true }, { unmetered_sessions: 2 }),
    "The real cost can be higher. Some sessions have no token count.",
    "uncounted sessions name no token volume",
  );
  assert.equal(
    WB.floorNote({ floor: true }, {}),
    "The real cost can be higher. Part of this spend could not be priced.",
  );
});

test("the pane state: no project, then error, then loading, then the document", () => {
  // No project wins over everything, since nothing was fetched.
  assert.equal(WB.state({ error: "boom", doc: {} }).kind, WB.EMPTY);
  assert.equal(WB.state({ project: "a/b", error: "boom", doc: {} }).kind, WB.ERROR);
  assert.equal(WB.state({ project: "a/b", error: "boom" }).message, "boom");
  assert.equal(WB.state({ project: "a/b", loading: true, doc: {} }).kind, WB.LOADING);
  assert.equal(WB.state({ project: "a/b" }).kind, WB.LOADING, "no document yet");

  const doc = {
    period: { key: "7d" },
    usd: 12.3,
    floor: true,
    unpriced: { tokens: 1_200_000, share: 0.12 },
  };
  const ready = WB.state({ project: "a/b", doc, period: "30d" });
  assert.equal(ready.kind, WB.READY);
  assert.equal(ready.project, "a/b");
  // The window is the one the document carries, not the one the control asked for.
  assert.equal(ready.periods.key, "7d");
  assert.equal(ready.periodLabel, "Last 7 days");
  assert.equal(ready.total, "$12.30+");
  assert.equal(ready.floor, true);
  assert.equal(
    ready.floorNote,
    "The real cost can be higher. 1.2M tokens (12.0%) could not be priced.",
  );
  assert.equal(ready.unpriced.any, true);
  assert.equal(ready.coverage.show, true);

  const priced = WB.state({ project: "a/b", doc: { usd: 1 } });
  assert.equal(priced.periods.key, "all");
  assert.equal(priced.floor, false);
  assert.equal(priced.floorNote, "");
  assert.equal(priced.unpriced.any, false);
  assert.equal(priced.coverage.show, false);
});

test("a ledger row shows words for its kind, its unpriced cause and its time", () => {
  const [run] = ledger({ records: [row({ unpriced_cause: "no_price" })] }).rows;
  assert.equal(run.kindLabel, "run");
  assert.equal(run.unpricedLabel, "no price");
  assert.equal(run.unpriced, "no_price", "the key stays for the filter");
  assert.notEqual(run.whenLabel, run.when, "the time is not the raw ISO text");
  const [chat] = ledger({
    interactive: [{ project: "acme/widget", agent: "cursor", session_id: "i1", tokens: null, unpriced_cause: "unmetered" }],
  }).rows;
  assert.equal(chat.unpricedLabel, "no token count");
});

// The period words: the control's own for a key it knows, else the document's
// own label, else "All time".
test("the pane state names the period from the control, then the document, then All time", () => {
  const label = (period) => WB.state({ project: "a/b", doc: { period } }).periodLabel;
  assert.equal(label({ key: "30d", label: "ignored" }), "Last 30 days");
  assert.equal(label({ key: "14d", label: "Last 14 days" }), "Last 14 days", "a key the control lacks");
  assert.equal(label({ key: "14d" }), "All time");
  assert.equal(label(), "All time");
  assert.equal(WB.state({ project: "a/b", doc: {} }).periods.key, "all");
});

// A document with no total and no tokens still draws: the unknown-cost label
// and a zero token meter, never `undefined`.
test("the pane state of a sparse document reads ~$? and a zero token meter", () => {
  const ready = WB.state({ project: "a/b", doc: {} });
  assert.equal(ready.total, "~$?");
  assert.deepEqual(
    [ready.meter, ready.tokensTotal, ready.tokensRaw, ready.meterRows, ready.deliveriesTruncated],
    ["", "0", 0, [], 0],
  );
  const counted = WB.state({ project: "a/b", doc: { tokens: { total: 1_200_000, parts: [{ key: "input", glyph: "↑", tokens: 1_200_000 }, { key: "output", glyph: "↓", tokens: 0 }] } } });
  assert.deepEqual([counted.meter, counted.tokensTotal, counted.tokensRaw], ["↑1.2M ↓0", "1.2M", 1200000]);
});

// Sessions with no token count are spend the pane cannot size: they alone
// mark the spend as partly unpriced, with no coverage bar to draw.
test("the pane state counts sessions with no token count as unpriced on their own", () => {
  const ready = WB.state({ project: "a/b", doc: { unpriced: { unmetered_sessions: 3 } } });
  assert.deepEqual(
    { any: ready.unpriced.any, unmetered: ready.unpriced.unmetered, label: ready.unpriced.label, share: ready.unpriced.share },
    { any: true, unmetered: 3, label: "", share: "" },
  );
  assert.deepEqual(
    ready.coverage,
    { show: false, priced: "0%", pricedLabel: "", pricedVolume: "", unpriced: "0%", unpricedLabel: "" },
  );
});

const days = (date) => WB.band({ activity: [{ date, usd: 1.2, deliveries: 1 }] }).days;

test("a day of the activity band is in the format of the browser, and a date it cannot read stays as sent", () => {
  const [day] = inLocale("en-US", () => days("2026-07-30"));
  assert.deepEqual([day.short, day.title], ["7/30", "7/30/2026 · $1.20 · 1 delivery"]);
  assert.equal(days("unknown")[0].short, "unknown");
});

// One document with each kind of figure: known, a floor, with no price, and none at all.
const FIGURES = {
  usd: 2350.586,
  floor: true,
  kpis: { deliveries: 1200, cost_per_delivery_median: 15, cost_per_delivery_mean: null, retry_burn_share: 0.382, cache_hit_share: null },
  tokens: { total: 12_400, parts: [{ key: "input", glyph: "↑", tokens: 12_400, share: 1 }] },
  deliveries: [{ issue: 7, usd: null, floor: true, tokens: 500, share: 0 }],
  models: [
    { model: "a", usd: 45, share: 0.75, tokens: 3_000_000, priced: true },
    { model: "unknown", usd: null, share: 0, tokens: 10 },
  ],
  overhead: { deliveries_usd: null, deliveries_floor: true, interactive_usd: 0, consolidation_usd: 1.5 },
};

const figuresShown = () => {
  const pane = WB.state({ project: "a/b", doc: FIGURES });
  return {
    total: pane.total,
    tiles: pane.tiles.map((t) => t.value),
    mean: pane.tiles[2].note,
    meter: [pane.meter, pane.meterRows[0].share],
    delivery: [pane.deliveryRows[0].value, pane.deliveryRows[0].share],
    models: pane.modelRows.map((m) => [m.value, m.share, m.tokens]),
    overhead: pane.overheadLines.map((o) => o.value),
    ledger: ledger({ records: [row({ tokens: { input: 1_234_567, output: null } })] }).rows[0].tokens.input,
  };
};

test("the figures of the Spend tab are in the format of the browser", () => {
  assert.deepEqual(inLocale("en-US", figuresShown), {
    total: "$2,350.59+",
    tiles: ["$2,350.59+", "1,200", "$15.00", "38.2%", "—"],
    mean: "Median · mean ~$?",
    meter: ["↑12.4k", "100.0%"],
    delivery: ["~$?", "0.0%"],
    models: [["$45.00", "75.0%", "3.0M"], ["~$?", "—", "10"]],
    overhead: ["~$?", "$0.00", "$1.50"],
    ledger: "1,234,567",
  });
  const portuguese = inLocale("pt-BR", figuresShown);
  assert.deepEqual(
    [portuguese.total, portuguese.meter[0], portuguese.tiles[3], portuguese.ledger],
    ["$2.350,59+", "↑12,4k", "38,2%", "1.234.567"],
  );
});

test("a day that nobody could price reads ~$?, and a day with no spend reads zero", () => {
  const activity = [
    { date: "2026-07-29", usd: null, floor: true, deliveries: 1 },
    { date: "2026-07-30", usd: 0, deliveries: 0 },
  ];
  assert.deepEqual(WB.band({ activity }).days.map((d) => [d.value, d.quiet]), [["~$?", false], ["$0.00", true]]);
});
