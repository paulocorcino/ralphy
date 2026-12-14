// Unit tests for the waiting count of the Consoles view head: the count of the rows
// whose agent waits, and the click that goes to the next one. The tests drive the
// component with fake stores and read what the bindings read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";

const REPO = "acme/app";
const IDS = ["a", "b", "c", "d", "e"];

// Five consoles of the open project; the ids in `waiting` have a waiting agent.
// `log` records each reveal and each scroll into view, in order.
function view(t, { waiting }) {
  const names = ["WBConsole", "document", "localStorage"];
  const saved = names.map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
  t.after(() => {
    for (const [n, d] of saved) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  const log = [];
  const desk = IDS.map((id) => ({
    id,
    agent: "codex",
    name: id,
    repo: REPO,
    kind: "agent",
    running: true,
  }));
  globalThis.WBConsole = {
    list: () => desk,
    reveal: (id) => {
      log.push(`reveal ${id}`);
      return { _term: { term: { focus: () => {} } } };
    },
  };
  globalThis.document = {
    addEventListener: () => {},
    querySelector: (selector) => ({ scrollIntoView: () => log.push(`scroll ${selector}`) }),
    querySelectorAll: () => [],
  };
  globalThis.localStorage = { getItem: () => null, setItem: () => {} };
  const since = "2026-12-09T10:00:00Z";
  const sessions = IDS.map((id, i) => ({
    id: i + 1,
    repo: REPO,
    agent: "codex",
    kind: "agent",
    record: id,
    started_at: 0,
    agent_state: { state: waiting.includes(id) ? "waiting" : "working", since },
  }));
  const tabs = { active: "consoles", tabOf: () => null, activate() {} };
  const data = wbConsolesView();
  data.$store = { projects: { liveSessions: sessions, openSlug: REPO, roster: [] }, tabs };
  data.$nextTick = (fn) => {
    fn();
    return Promise.resolve();
  };
  data.init();
  return { data, log };
}

const head = (data) => `${data.headText()} ${data.waitingText()}`.trim();
const reveals = (log) => log.filter((x) => x.startsWith("reveal ")).map((x) => x.slice(7));

test("the head counts the waiting consoles", (t) => {
  assert.equal(head(view(t, { waiting: ["b", "d"] }).data), "CONSOLES 5 · 2 waiting");
  const none = view(t, { waiting: [] }).data;
  assert.equal(head(none), "CONSOLES 5");
  assert.equal(none.hasWaiting(), false);
  assert.equal(view(t, { waiting: ["b"] }).data.hasWaiting(), true);
  assert.match(partMarkup("wb-consoles-view.part.html"), /x-text="waitingText\(\)"/u);
});

test("the count goes to the next waiting console", (t) => {
  const { data, log } = view(t, { waiting: ["b", "d"] });
  data.nextWaiting();
  data.nextWaiting();
  data.nextWaiting();
  assert.deepEqual(reveals(log), ["b", "d", "b"]);
  assert.equal(data.isSelected({ id: "b" }), true);
  assert.equal(log.filter((x) => x.startsWith("scroll ")).length, 3);
});

test("the count click does not fold", (t) => {
  const { data } = view(t, { waiting: ["b"] });
  data.nextWaiting();
  assert.equal(data.folded, false);
  const html = partMarkup("wb-consoles-view.part.html");
  assert.match(html, /@click\.stop="nextWaiting\(\)"/u);
  assert.match(html, /@keydown\.enter\.stop/u);
});
