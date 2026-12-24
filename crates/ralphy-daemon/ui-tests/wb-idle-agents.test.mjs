// Unit tests for Settings → Automatic sleep → Idle agents now (wb-idle-agents.ts), over the
// shared replies `api-sessions-idle` and `api-sessions-idle-deactivate`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bindingNames, fixture, loadComponent, partMarkup, swapFetch } from "./harness.mjs";
import { idleQuestion } from "../assets/ui/wb-idle-agents.ts";

const LIST = "GET /api/sessions/idle";
const SLEEP = "POST /api/sessions/idle/deactivate";
const AT = 1_770_000_000_000;
const ONE = { ...fixture("api-sessions-idle"), awake: 2, listed_at: AT };
ONE.idle = ONE.idle.map((row) => ({ ...row, id: 7 }));
const NONE = { listed_at: AT, idle: [], awake: 2 };

// The row, with a daemon that gives the `lists` in order and `end` to the button.
function openRow(t, { lists, end, agrees = true }) {
  const seen = { sent: [], asked: [] };
  swapFetch(t, (url, init = {}) => {
    const route = `${init.method} ${url}`;
    // Another module of the page can still ask for the desk.
    if (route !== LIST && route !== SLEEP) return Promise.resolve({ ok: false, status: 404 });
    seen.sent.push(init.body === undefined ? route : [route, JSON.parse(init.body)]);
    const body = route === LIST ? lists.shift() : end;
    const ok = body !== undefined;
    return Promise.resolve({ ok, status: ok ? 200 : 500, json: () => Promise.resolve(body) });
  });
  const { scope } = loadComponent("wbIdleAgents");
  scope.$store = {
    modals: {
      askConfirm: (opts) => {
        seen.asked.push(opts);
        seen.busy = scope.busy;
        return Promise.resolve(agrees);
      },
    },
  };
  return { s: scope, seen };
}

test("the button shows the list, then ends the consoles it showed", async (t) => {
  const { s, seen } = openRow(t, { lists: [ONE, NONE], end: fixture("api-sessions-idle-deactivate") });
  await s.sleep();
  assert.deepEqual(seen.sent, [LIST, [SLEEP, { ids: [7], listed_at: AT }], LIST]);
  assert.equal(seen.busy, true, "the button is off while the question is open");
  assert.equal(seen.asked[0].message, "fincal #1 · idle under 1 min\n\n2 more stay awake.");
  assert.deepEqual([s.note, s.count, s.busy], ["1 agent went to sleep.", 0, false]);
});

test("a console that is in use again is told", async (t) => {
  const { s } = openRow(t, { lists: [ONE, NONE], end: { deactivated: 0, stayed: 1 } });
  await s.sleep();
  assert.equal(s.note, "0 agents went to sleep. 1 more stays awake.");
});

test("what ended is told also when the new count fails", async (t) => {
  const { s } = openRow(t, { lists: [ONE], end: fixture("api-sessions-idle-deactivate") });
  await s.sleep();
  assert.equal(s.note, "1 agent went to sleep.");
});

test("nothing ends with no yes, no idle agent or no answer", async (t) => {
  const no = openRow(t, { lists: [ONE], agrees: false });
  await no.s.sleep();
  assert.deepEqual(no.seen.sent, [LIST]);
  const none = openRow(t, { lists: [NONE] });
  await none.s.sleep();
  assert.deepEqual([none.seen.asked.length, none.s.note], [0, "No agent is idle now."]);
  const broken = openRow(t, { lists: [] });
  await broken.s.sleep();
  assert.equal(broken.s.note, "Could not put the idle agents to sleep: the daemon answered 500.");
  assert.equal(broken.s.busy, false);
});

test("the row says how many agents are idle", async (t) => {
  const { s } = openRow(t, { lists: [ONE, NONE] });
  assert.equal(s.help(), "Shows the list first.");
  s.init();
  await new Promise(setImmediate);
  assert.equal(s.help(), "Shows the list first. 1 agent is idle.");
  await s.load();
  assert.equal(s.help(), "Shows the list first. 0 agents are idle.");
  await s.load();
  assert.equal(s.note, "Could not read the idle agents: the daemon answered 500.");
});

test("the question names the longest idle console first", () => {
  const idle = [
    { id: 1, name: "site #2", idle_minutes: 15 },
    { id: 2, name: "ralphy #1", idle_minutes: 180 },
  ];
  assert.deepEqual(idleQuestion({ idle, awake: 0 }), {
    title: "Put 2 agents to sleep?",
    message: "ralphy #1 · idle 3 h\nsite #2 · idle 15 min",
    confirmLabel: "Sleep",
  });
});

// pin: the markup reads only names its component can see.
test("every name the row's markup reads is its own", () => {
  const part = partMarkup("wb-settings-dialog.part.html");
  const from = part.indexOf('x-data="wbIdleAgents"');
  const markup = part.slice(from, part.indexOf('<div class="set-row"', from));
  const { scope } = loadComponent("wbIdleAgents");
  const names = [...markup.matchAll(/\s(?:x-(?!data)[\w:.-]+|[@:][\w:.-]+)="([^"]*)"/gu)].flatMap(
    ([, value]) => bindingNames(value),
  );
  assert.ok(names.length > 3, "the row has bindings");
  for (const name of names) assert.ok(name in scope, `${name} is not in wbIdleAgents`);
});
