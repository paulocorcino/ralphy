// Unit tests for the state of a Consoles view row (wb-consoles-view-state.ts and the
// clock of wb-consoles-view.ts): the spinner, the haloed dot, the dimmed row, the
// time since the state began, and the one timer.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";
import { resetText } from "../assets/ui/wb-quota.ts";

const REPO = "acme/app";
const FRAMES = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";
const T0 = Date.parse("2026-12-09T10:00:00Z");

// One console `c1` of the open project, whose agent block is `block` (or none).
// `reduce` is the answer of `prefers-reduced-motion`; `timers` lists the live intervals.
function view(t, { block, kind = "agent", running = true, reduce = false } = {}) {
  const names = ["WBConsole", "document", "localStorage", "window"];
  const saved = names.map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
  t.after(() => {
    for (const [n, d] of saved) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  const timers = new Map();
  let next = 1;
  const desk = [{ id: "c1", agent: "codex", name: "app #1", repo: REPO, kind, running }];
  globalThis.WBConsole = { list: () => desk };
  globalThis.document = { addEventListener: () => {} };
  globalThis.localStorage = { getItem: () => null, setItem: () => {} };
  globalThis.window = {
    matchMedia: () => ({ matches: reduce }),
    setInterval: (fn, ms) => (timers.set(next, { fn, ms }), next++),
    clearInterval: (id) => timers.delete(id),
  };
  const session = { id: 1, repo: REPO, agent: "codex", kind, record: "c1", started_at: 0 };
  if (block) session.agent_state = block;
  const data = wbConsolesView();
  data.$store = { projects: { liveSessions: [session], openSlug: REPO, roster: [] } };
  data.init();
  data.sideOpen = true;
  return { data, timers, row: () => data.rows()[0] };
}

const state = (name, since = new Date(T0).toISOString()) => ({ state: name, since });

test("a working row shows the spinner", (t) => {
  const { data, row } = view(t, { block: state("working") });
  assert.equal(row().look.spinner, true);
  assert.equal(row().look.dotShown, false);
  assert.ok(FRAMES.includes(data.frame()));
  assert.notEqual(data.frame(), "");
  data.tick = 3;
  assert.equal(data.frame(), "⠸");
  assert.match(partMarkup("wb-consoles-view.part.html"), /x-text="frame\(\)"/u);
});

test("a waiting row shows the haloed dot", (t) => {
  const { data, row } = view(t, { block: state("waiting") });
  assert.equal(row().look.spinner, false);
  assert.match(row().look.dot, /\bwaiting\b/u);
  assert.match(row().look.dot, /\bhalo\b/u);
  assert.match(data.rowClass(row()), /\bstrong\b/u);
});

test("a done row keeps its text and shows the grey dot", (t) => {
  const { data, row } = view(t, { block: state("done") });
  assert.equal(row().look.dot, "");
  assert.equal(row().look.dotShown, true);
  assert.doesNotMatch(data.rowClass(row()), /\b(muted|strong|exited)\b/u);
});

test("a row with no process shows the hollow dot", (t) => {
  const { data, row } = view(t, { block: state("done"), running: false });
  assert.equal(row().look.dot, "off");
  assert.match(data.rowClass(row()), /\bexited\b/u);
});

test("silent and unknown keep their dots, and a plain console shows none", (t) => {
  const silent = view(t, { block: { source: "silent", reason: "no hook", since: "" } });
  assert.equal(silent.row().look.dot, "silent");
  const unknown = view(t, { block: state("unknown") });
  assert.equal(unknown.row().look.dot, "");
  assert.equal(unknown.data.rowClass(unknown.row()), "");
  const plain = view(t, { kind: "console" });
  assert.equal(plain.data.dotShown(plain.row()), false, "a running shell has no state to show");
  assert.equal(plain.row().look.spinner, false);
  const stopped = view(t, { kind: "console", running: false });
  assert.equal(stopped.data.dotShown(stopped.row()), false, "nor does a stopped one");
  assert.match(stopped.data.rowClass(stopped.row()), /\bexited\b/u, "its dimmed row says it");
});

test("the time follows since", (t) => {
  let at = T0 + 3 * 60000;
  t.mock.method(Date, "now", () => at);
  const { data, row, timers } = view(t, { block: state("waiting") });
  data.syncClock();
  assert.equal(data.ageOf(row()), "3m");
  assert.equal([...timers.values()].length, 1);
  at = T0 + 4 * 60000;
  [...timers.values()][0].fn();
  assert.equal(data.ageOf(row()), "4m");
});

test("a clock that starts again shows the time of now", (t) => {
  let at = T0 + 3 * 60000;
  t.mock.method(Date, "now", () => at);
  const { data, row, timers } = view(t, { block: state("waiting") });
  data.syncClock();
  data.folded = true;
  data.syncClock();
  assert.equal(timers.size, 0);
  at = T0 + 10 * 60000;
  data.folded = false;
  data.syncClock();
  assert.equal(data.ageOf(row()), "10m", "before the first beat");
});

test("the clock beats for a spinner and stops when nothing needs it", (t) => {
  const { data, timers } = view(t, { block: state("working") });
  data.syncClock();
  assert.deepEqual([...timers.values()].map((x) => x.ms), [90]);
  [...timers.values()][0].fn();
  assert.equal(data.tick, 1);
  data.folded = true;
  data.syncClock();
  assert.equal(timers.size, 0);
});

test("reduced motion keeps one frame and a slow clock", (t) => {
  const { data, timers } = view(t, { block: state("working"), reduce: true });
  data.syncClock();
  assert.deepEqual([...timers.values()].map((x) => x.ms), [1000]);
  data.tick = 5;
  assert.equal(data.frame(), "⠋");
});

test("a working row shows a chip per kind of background task", (t) => {
  const block = { ...state("working"), background: 3, background_subagents: 1 };
  const { row } = view(t, { block: { ...block, detail: "1 subagent, 2 shells" } });
  assert.equal(row().tasks.shown, true);
  assert.equal(row().tasks.agents, "1");
  assert.equal(row().tasks.shells, "2");
  assert.equal(row().tasks.title, "Background tasks: 1 subagent, 2 shells");
});

test("a kind with no task shows no chip", (t) => {
  const block = { ...state("working"), background: 2, background_subagents: 2 };
  const { row } = view(t, { block });
  assert.equal(row().tasks.agents, "2");
  assert.equal(row().tasks.shells, "");
});

test("a working row with no background task shows no chip", (t) => {
  const { row } = view(t, { block: state("working") });
  assert.equal(row().tasks.shown, false);
});

test("only a working row shows the chips", (t) => {
  const { row } = view(t, { block: { ...state("done"), background: 1 } });
  assert.equal(row().tasks.shown, false);
});

test("the spinner is fainter while only the background tasks work", (t) => {
  const block = { ...state("working"), background: 1, only_background: true };
  const faint = view(t, { block });
  assert.match(faint.data.rowClass(faint.row()), /\bbackground-only\b/u);
  assert.equal(faint.row().look.spinner, true);
  const lead = view(t, { block: { ...block, only_background: false } });
  assert.doesNotMatch(lead.data.rowClass(lead.row()), /\bbackground-only\b/u);
});

test("a row at a usage limit shows the clock until the limit resets", (t) => {
  let at = T0 + 60000;
  t.mock.method(Date, "now", () => at);
  const resets = new Date(T0 + 30 * 60000);
  const block = { ...state("done"), stopped: "limit", resets_at: resets.toISOString() };
  const { data, row, timers } = view(t, { block });
  data.syncClock();
  assert.equal(data.limitShown(row()), true);
  assert.equal(data.dotShown(row()), false);
  assert.equal(data.stopTitle(row()), `Usage limit reached. ${resetText(block.resets_at, at)}.`);
  at = T0 + 30 * 60000;
  [...timers.values()][0].fn();
  assert.equal(data.limitShown(row()), false);
  assert.equal(data.dotShown(row()), true);
  assert.equal(data.stopTitle(row()), "The usage limit was reset.");
});

test("a closed console shows no clock", (t) => {
  const block = { ...state("done"), stopped: "limit" };
  const { data, row } = view(t, { block, running: false });
  assert.equal(data.limitShown(row()), false);
  assert.equal(data.dotShown(row()), true);
});

test("a limit with no reset time keeps the clock, and a failed turn keeps the dot", (t) => {
  const limit = view(t, { block: { ...state("done"), stopped: "limit" } });
  assert.equal(limit.data.limitShown(limit.row()), true);
  assert.equal(limit.data.stopTitle(limit.row()), "Usage limit reached.");
  const error = view(t, { block: { ...state("done"), stopped: "error" } });
  assert.equal(error.data.limitShown(error.row()), false);
  assert.equal(error.data.dotShown(error.row()), true);
  assert.equal(error.data.stopTitle(error.row()), "The last turn failed.");
  const done = view(t, { block: state("done") });
  assert.equal(done.data.stopTitle(done.row()), "");
});
