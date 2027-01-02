// Unit tests for assets/ui/wb-quota.ts and the plan quota ring of the Consoles
// menu (wb-console-menu.ts): the view of a row over the shared reply
// `api-quota`, its details, and the page poll of `GET /api/quota`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fixture, loadComponent, partMarkup, UI, valueIn } from "./harness.mjs";
import { quotaDetails, readingAge, startQuotaPoll } from "../assets/ui/wb-quota.ts";

const ROSTER = [
  { id: "claude", label: "claude", accelerator: "1", quota: false },
  { id: "codex", label: "codex", accelerator: "2", quota: true },
];

// The shared reply with the codex reading changed by `edit`.
function replyWith(edit) {
  const reply = fixture("api-quota");
  edit(reply.agents.find((a) => a.agent === "codex"));
  return reply;
}

// The menu rows of a page whose open project got `reply`.
function rowsWith(reply) {
  const { scope, shell } = loadComponent("wbConsoleMenu", { magics: { $nextTick: () => {} } });
  shell.$store.projects.roster = ROSTER;
  shell.$store.projects.setOpen("o/r");
  scope.showQuota("o/r", reply);
  const rows = scope.consoleItems();
  return { scope, row: (kind) => rows.find((it) => it.kind === kind) };
}

function menuMarkup() {
  const html = partMarkup("wb-consoles-view.part.html");
  return html.slice(html.indexOf('x-data="wbConsoleMenu"'));
}

// The value of `attr` on the first tag whose class list has `cls`.
function attrOf(markup, cls, attr) {
  const tag = markup.match(new RegExp(`<[^>]*class="[^"]*\\b${cls}\\b[^"]*"[^>]*>`, "u"));
  assert.ok(tag, `the menu has an element of class ${cls}`);
  const value = tag[0].match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// The `width` of the CSS rule whose selector is exactly `selector`.
function widthOf(selector) {
  const css = readFileSync(join(UI, "styles", "05-workspace.css"), "utf8");
  const at = css.indexOf(`\n${selector} {`);
  assert.ok(at >= 0, `the styles have a rule ${selector}`);
  const body = css.slice(at, css.indexOf("}", at));
  const width = body.match(/\n\s*width:\s*([^;]+);/u);
  assert.ok(width, `the rule ${selector} sets a width`);
  return width[1].trim();
}

test("a row with no quota keeps an empty ring slot", () => {
  const { row } = rowsWith(fixture("api-quota"));
  const markup = menuMarkup();
  const slotShown = attrOf(markup, "quota-slot", "x-show");
  const ringShown = attrOf(markup, "quota-ring", "x-show");
  for (const kind of ["claude", "console"]) {
    const it = row(kind);
    assert.equal(valueIn({ it }, slotShown), true, `${kind} keeps the empty slot`);
    assert.equal(valueIn({ it }, ringShown), false, `${kind} has no ring`);
  }
  const codex = row("codex");
  assert.equal(valueIn({ it: codex }, slotShown), false);
  assert.equal(valueIn({ it: codex }, ringShown), true);
  assert.equal(widthOf(".quota-slot"), widthOf(".quota-ring"));
});

test("the ring shows the used percent or a dash", () => {
  const shown = rowsWith(fixture("api-quota")).row("codex").quota;
  assert.equal(shown.text, "40");
  assert.doesNotMatch(shown.cls, /is-empty/u);

  const rounded = replyWith((a) => {
    a.reading.ring.percent = 39.6;
  });
  assert.equal(rowsWith(rounded).row("codex").quota.text, "40");

  const none = rowsWith(replyWith((a) => (a.reading = null))).row("codex").quota;
  assert.equal(none.text, "-");
  assert.match(none.cls, /\bis-empty\b/u);

  const missing = rowsWith({ enabled: true, agents: [] }).row("codex").quota;
  assert.equal(missing.text, "-", "an agent with a quota and no entry shows the dash");
  assert.equal(missing.has, true, "it keeps its button");
});

test("a full five-hour window marks the ring", () => {
  const markup = menuMarkup();
  const clockShown = attrOf(markup, "quota-clock", "x-show");
  const calm = rowsWith(fixture("api-quota")).row("codex");
  assert.equal(valueIn({ it: calm }, clockShown), false);
  assert.doesNotMatch(calm.quota.cls, /is-full/u);

  const full = rowsWith(
    replyWith((a) => {
      a.reading.ring.five_hour_full = true;
      a.reading.limits[1].used_percent = 100;
    }),
  ).row("codex");
  assert.match(full.quota.cls, /\bis-full\b/u);
  assert.equal(valueIn({ it: full }, clockShown), true);
  assert.equal(full.quota.text, "40", "the number stays the weekly one");
});

test("the details list each limit with its reset and the age", () => {
  const { reading } = fixture("api-quota").agents.find((a) => a.agent === "codex");
  const now = Date.parse(reading.taken_at) + 5 * 60000;
  const rows = quotaDetails(reading, now);
  assert.deepEqual(
    rows.map((r) => [r.name, r.percent]),
    [
      ["Weekly", "40%"],
      ["5 hours", "12%"],
    ],
  );
  assert.match(rows[0].reset, /^Resets \S/u);
  assert.match(rows[1].reset, /^Resets \S/u);
  assert.equal(readingAge(reading.taken_at, now), "Read 5m ago");

  const grouped = {
    ...reading,
    ring: { percent: 70, five_hour_full: false, group: "Opus" },
    limits: [
      { group: "Opus", window: "weekly", minutes: 10080, used_percent: 70, resets_at: null },
      { group: null, window: "weekly", minutes: 10080, used_percent: 30, resets_at: null },
      { group: "Opus", window: "five_hour", minutes: 300, used_percent: 100, resets_at: null },
    ],
  };
  const lines = quotaDetails(grouped, now).map((r) => [
    r.heading ? r.group : "",
    r.name,
    /\bis-ring\b/u.test(r.groupCls),
  ]);
  assert.deepEqual(
    lines,
    [
      ["", "Weekly", false],
      ["Opus", "Weekly", true],
      ["", "5 hours", true],
    ],
    "the limits of no group come first; a group has one heading over its windows",
  );
  assert.match(quotaDetails(grouped, now)[2].percentCls, /\bis-spent\b/u);
  assert.equal(quotaDetails(grouped, now)[0].reset, "", "no reset time gives no reset text");
});

test("a window of no known length is named by its group", () => {
  const { reading } = fixture("api-quota").agents.find((a) => a.agent === "codex");
  const copilot = {
    ...reading,
    ring: { percent: 100, five_hour_full: false, group: "chat" },
    limits: [
      { group: "chat", window: "other", minutes: null, used_percent: 100, resets_at: null },
      { group: "completions", window: "other", minutes: null, used_percent: 0, resets_at: null },
    ],
  };
  const lines = quotaDetails(copilot, Date.parse(reading.taken_at)).map((r) => [
    r.heading,
    r.name,
    r.percent,
    /\bis-ring\b/u.test(r.nameCls),
  ]);
  assert.deepEqual(lines, [
    [false, "chat", "100%", true],
    [false, "completions", "0%", false],
  ]);
});

test("a window of no known length keeps its name outside a group of its own", () => {
  const { reading } = fixture("api-quota").agents.find((a) => a.agent === "codex");
  const mixed = {
    ...reading,
    ring: { percent: 40, five_hour_full: false, group: null },
    limits: [
      { group: null, window: "other", minutes: null, used_percent: 40, resets_at: null },
      { group: "Gemini", window: "other", minutes: null, used_percent: 30, resets_at: null },
      { group: "Gemini", window: "weekly", minutes: 10080, used_percent: 20, resets_at: null },
    ],
  };
  const lines = quotaDetails(mixed, Date.parse(reading.taken_at)).map((r) => [
    r.heading ? r.group : "",
    r.name,
  ]);
  assert.deepEqual(
    lines,
    [
      ["", "Other"],
      ["Gemini", "Other"],
      ["", "Weekly"],
    ],
    "no group, or a group with a named window, keeps the heading and the Other name",
  );
});

test("the ring button opens the details and opens no console", () => {
  const { scope, row } = rowsWith(fixture("api-quota"));
  const calls = [];
  const real = globalThis.WBConsole;
  globalThis.WBConsole = { open: (o) => calls.push(o), count: () => 0 };
  try {
    scope.agentMenu = true;
    const codex = row("codex");
    assert.equal(
      attrOf(menuMarkup(), "quota-ring", "@click.stop"),
      "toggleQuotaDetails(it, $event)",
    );
    scope.toggleQuotaDetails(codex);
    assert.equal(scope.quotaDetailsShown(codex), true);
    assert.equal(scope.agentMenu, true, "the menu stays open");
    scope.toggleQuotaDetails(codex);
    assert.equal(scope.quotaDetailsShown(codex), false, "a second click closes it");
  } finally {
    globalThis.WBConsole = real;
  }
  assert.deepEqual(calls, []);
});

test("a pointer click on the ring leaves no focus outline; a key keeps it", (t) => {
  const { scope, row } = rowsWith(fixture("api-quota"));
  const real = globalThis.HTMLElement;
  globalThis.HTMLElement = class {
    blurred = false;
    blur() {
      this.blurred = true;
    }
  };
  t.after(() => (globalThis.HTMLElement = real));
  const clicked = new globalThis.HTMLElement();
  scope.toggleQuotaDetails(row("codex"), { detail: 1, currentTarget: clicked });
  assert.equal(clicked.blurred, true);
  const keyed = new globalThis.HTMLElement();
  scope.toggleQuotaDetails(row("codex"), { detail: 0, currentTarget: keyed });
  assert.equal(keyed.blurred, false);
});

test("a ring that shows a dash opens no empty details", () => {
  const { scope, row } = rowsWith(replyWith((a) => (a.reading = null)));
  const codex = row("codex");
  scope.toggleQuotaDetails(codex);
  assert.equal(scope.quotaOpen, "codex");
  assert.equal(scope.quotaDetailsShown(codex), false, "there is no limit to list");
});

// A page whose timers run only when the test says so.
function fakePage(visibility = "visible") {
  const timers = [];
  const listeners = {};
  const on = (name, fn) => (listeners[name] ||= []).push(fn);
  const win = {
    setTimeout: (fn, ms) => timers.push({ fn, ms, live: true }),
    clearTimeout: (id) => {
      if (timers[id - 1]) timers[id - 1].live = false;
    },
    addEventListener: on,
  };
  const doc = { visibilityState: visibility, addEventListener: on };
  const next = () => {
    const live = timers.filter((t) => t.live);
    assert.equal(live.length, 1, "one timer waits");
    return live[0];
  };
  const run = async () => {
    const t = next();
    t.live = false;
    t.fn();
    await settle();
  };
  const fire = async (name) => {
    for (const fn of listeners[name] || []) fn();
    await settle();
  };
  return { win, doc, next, run, fire };
}

const settle = () =>
  new Promise((resolve) => {
    setImmediate(resolve);
  });

test("a refused agent has the clock and the words, and keeps the vendor's percent", () => {
  const { row } = rowsWith(
    replyWith((agent) => {
      agent.reading.refused = true;
    }),
  );
  const { quota } = row("codex");
  assert.deepEqual([quota.text, quota.cls, quota.clock], ["40", "is-full", true]);
  const words = attrOf(menuMarkup(), "quota-refused", "x-show");
  assert.equal(valueIn({ it: row("codex") }, words), true);
  assert.equal(valueIn({ it: rowsWith(fixture("api-quota")).row("codex") }, words), false);
});

test("the quota poll runs only while visible with a project open", async () => {
  const page = fakePage();
  let repo = "o/r";
  let reply = fixture("api-quota");
  const asked = [];
  const shown = [];
  startQuotaPoll(page.win, page.doc, {
    repo: () => repo,
    read: (r) => {
      asked.push(r);
      return Promise.resolve(reply);
    },
    show: (r) => shown.push(r),
  });
  await settle();
  assert.deepEqual(asked, ["o/r"], "it asks at once");
  assert.deepEqual(shown, ["o/r"]);
  assert.equal(page.next().ms, 60000);

  await page.run();
  assert.equal(asked.length, 2, "it asks again after 60 s");

  page.doc.visibilityState = "hidden";
  await page.run();
  assert.equal(asked.length, 2, "a hidden page does not ask");
  assert.equal(page.next().ms, 60000);

  page.doc.visibilityState = "visible";
  await page.fire("visibilitychange");
  assert.equal(asked.length, 3, "it asks at once when the page is shown");

  repo = null;
  await page.run();
  assert.equal(asked.length, 3, "with no project open it does not ask");

  repo = "o/other";
  await page.fire("workbench:project-changed");
  assert.deepEqual(asked.slice(3), ["o/other"], "it asks at once for a project just opened");

  repo = "o/r";
  reply = replyWith((a) => (a.reading_now = true));
  await page.fire("workbench:logged-in");
  assert.equal(asked.length, 5, "it asks at once on login");
  assert.equal(page.next().ms, 5000, "a read that runs is asked again after 5 s");
});
