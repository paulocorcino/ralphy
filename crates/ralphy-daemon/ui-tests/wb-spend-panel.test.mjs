// Unit tests for assets/ui/wb-spend-panel.ts, the Alpine component of the Spend
// tab: the spend document, the Ledger rows, the period and the pane. The
// component is built with `loadComponent`, so every test here also fails when
// it reads a shell() name it does not list in `uses`, or assigns a shell()
// field (ADR-0073 D4).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fleetRows } from "../assets/ui/wb-projects-fleet.ts";
import { assembledPage, loadComponent, loadShell, partMarkup, withoutComments } from "./harness.mjs";

// The part that holds the Spend tab's markup.
const PART = "wb-spend-panel.part.html";

// One page with the shell and the Spend tab, and a window that delivers the
// events it is sent, as the browser does. `init()` adds the listeners, as
// Alpine does when it builds the component.
function page() {
  const listeners = {};
  const loaded = loadShell({
    window: {
      addEventListener: (type, fn) => (listeners[type] ||= []).push(fn),
      dispatchEvent: (e) => {
        for (const fn of listeners[e.type] || []) fn(e);
        return true;
      },
    },
  });
  const spend = loadComponent("wbSpend", { from: loaded, magics: { $nextTick: (fn) => fn() } });
  spend.scope.init();
  const fire = (type, detail = null) => loaded.window.dispatchEvent({ type, detail });
  return { loaded, shell: loaded.state, spend: spend.scope, fire };
}

// ---- the component and its markup ---------------------------------------------

test("wbSpend lists only shell() names in uses, and its members left shell()", () => {
  const { data, shell } = loadComponent("wbSpend");
  for (const n of data.uses) assert.ok(n in shell, n);
  for (const n of Object.keys(data)) {
    if (n !== "uses" && n !== "init") assert.ok(!(n in shell), `shell() still has ${n}`);
  }
});

// pin: the rail button asks for the tab with an event, and the element hears it —
// node runs no Alpine over the page, so only its text shows the wiring.
test("the rail button asks the Spend tab to open with workbench:spend-open", () => {
  const outside = withoutComments(assembledPage("index.html", { skip: PART }));
  assert.match(outside, /\$dispatch\('workbench:spend-open'\)/u);
  assert.match(partMarkup(PART), /@workbench:spend-open\.window="openSpend\(\)"/u);
});

// ---- the workbench events ------------------------------------------------------

test("each workbench event reaches the Spend tab", () => {
  const { shell, spend, fire } = page();
  const calls = [];
  spend.refreshSpend = () => calls.push("refresh");
  spend.loadSpend = () => calls.push("load");
  shell.$store.projects.setOpen("o/r");
  fire("workbench:spend-refresh");
  assert.deepEqual(calls, ["refresh"]);
  // The tab came to the front: only a document of another project is read again.
  spend.spend = { loading: false, error: "", doc: {}, slug: "o/r" };
  fire("workbench:spend-shown");
  assert.deepEqual(calls, ["refresh"]);
  spend.spend = { loading: false, error: "", doc: {}, slug: "o/x" };
  fire("workbench:spend-shown");
  assert.deepEqual(calls, ["refresh", "refresh"]);
  // The open panels read again, and a closed Spend tab reads nothing.
  shell.$store.tabs.tabs = shell.$store.tabs.tabs.filter((t) => t.id !== "spend");
  fire("workbench:panels-reread");
  assert.deepEqual(calls, ["refresh", "refresh"]);
  shell.$store.tabs.tabs.push({ id: "spend", kind: "spend" });
  fire("workbench:panels-reread");
  assert.deepEqual(calls, ["refresh", "refresh", "load"]);
});

test("opening the Spend tab asks the shell for its tab, then reads it", () => {
  const { spend, loaded } = page();
  const order = [];
  // The shell's own `init()` hears the request (app.test.mjs).
  loaded.window.addEventListener("workbench:tab-open", (e) => order.push(`tab:${e.detail.tab.id}:${e.detail.tab.kind}`));
  spend.loadSpend = () => order.push("load");
  spend.openSpend();
  assert.deepEqual(order, ["tab:spend:spend", "load"], "the tab is asked for before the read");
});

// ---- the views ------------------------------------------------------------------

test("spendView shows the spend document only for the project that is open", () => {
  const { shell, spend } = page();
  spend.spend = { loading: false, error: "", doc: { total: "~$1.00" }, slug: "owner/a" };
  assert.equal(spend.spendView().kind, "empty", "no project open");
  shell.$store.projects.setOpen("owner/a");
  assert.equal(spend.spendView().kind, "ready");
  assert.equal(spend.spendView().total, "~$1.00");
  // A document read for another project is stale: the pane waits for its own.
  shell.$store.projects.setOpen("owner/b");
  assert.equal(spend.spendView().kind, "loading");
});

test("the Spend view takes the titles the board already holds, and loads nothing", () => {
  const { loaded, shell, spend } = page();
  shell.$store.projects.setOpen("o/r");
  shell.loadBoard = () => assert.fail("the Spend view must not load the board");
  shell.$store.board.boardIssues = { "o/r": [{ number: 251, title: "the retry" }], "o/x": [{ number: 9, title: "other" }] };
  loaded.window.WBSpend = { state: (view) => view };
  assert.deepEqual(spend.spendView().issues, [{ number: 251, title: "the retry" }]);
  // CONTROL: a store that holds nothing for the project gives no titles.
  shell.$store.board.boardIssues = {};
  assert.deepEqual(spend.spendView().issues, []);
});

test("a period change drops the Ledger rows and reads the pane that is shown", () => {
  const { spend } = page();
  const calls = [];
  spend.loadSpend = () => calls.push("spend");
  spend.loadLedger = () => calls.push("ledger");
  spend.ledger.slug = "o/r";
  spend.setSpendPeriod("7d");
  assert.deepEqual([spend.spendPeriod, spend.ledger.slug, calls], ["7d", null, ["spend"]]);
  spend.setSpendPane("ledger");
  spend.setSpendPeriod("30d");
  assert.deepEqual(calls, ["spend", "ledger", "spend", "ledger"]);
});

// ---- the Ledger read --------------------------------------------------------------

// `GET /api/usage` answered by `reply` (a response, or a throw for no answer).
async function withUsage(reply, run) {
  const real = globalThis.fetch;
  const urls = [];
  globalThis.fetch = (url) => { // own: a test calls withUsage in a loop; each swap ends before the next
    urls.push(String(url));
    if (reply instanceof Error) throw reply;
    return Promise.resolve(reply);
  };
  try {
    return await run(urls);
  } finally {
    globalThis.fetch = real; // own: the restore of the swap above
  }
}

const usageReply = (ok, body) => ({ ok, status: ok ? 200 : 500, json: () => Promise.resolve(body) });

test("a Ledger read keeps the rows of the open project and the period", async () => {
  const { shell, spend } = page();
  shell.$store.projects.setOpen("o/r");
  spend.spendPeriod = "7d";
  const body = { records: [{ id: 1 }], interactive: "junk", missing: [{ peer: "p" }], daemon_id: "d1" };
  await withUsage(usageReply(true, body), async (urls) => {
    await spend.loadLedger();
    assert.match(urls[0], /project=o%2Fr/u);
    assert.match(urls[0], /period=7d/u);
  });
  assert.deepEqual(
    [spend.ledger.records, spend.ledger.interactive, spend.ledger.missing, spend.ledger.daemonId, spend.ledger.slug, spend.ledger.error],
    [[{ id: 1 }], [], [{ peer: "p" }], "d1", "o/r", ""],
  );
});

test("a refused or unanswered Ledger read says so and shows no rows", async () => {
  for (const reply of [usageReply(false, {}), new Error("socket closed")]) {
    const { shell, spend } = page();
    shell.$store.projects.setOpen("o/r");
    await withUsage(reply, () => spend.loadLedger());
    assert.equal(spend.ledger.error, "Could not load the ledger: the daemon did not answer.");
    assert.deepEqual(spend.ledger.records, []);
    assert.equal(spend.ledger.loading, false);
  }
});

test("a Ledger read that lands after a project switch writes no rows", async () => {
  const { shell, spend } = page();
  shell.$store.projects.setOpen("o/r");
  await withUsage(usageReply(true, { records: [{ id: 1 }] }), async () => {
    const read = spend.loadLedger();
    shell.$store.projects.setOpen("o/x");
    await read;
  });
  assert.deepEqual([spend.ledger.records, spend.ledger.slug, spend.ledger.loading], [[], null, false]);
});

test("the refresh control waits while a read is out or no project is open", () => {
  const { spend, shell } = page();
  shell.$store.projects.setOpen("o/r");
  assert.equal(spend.spendRefreshDisabled(), false);
  spend.ledger.loading = true;
  assert.equal(spend.spendRefreshDisabled(), true, "a ledger read is out");
  spend.ledger.loading = false;
  spend.spend.loading = true;
  assert.equal(spend.spendRefreshDisabled(), true, "a spend read is out");
  spend.spend.loading = false;
  shell.$store.projects.setOpen(null);
  assert.equal(spend.spendRefreshDisabled(), true, "no project is open");
});

test("a delivery names its execute attempts", () => {
  const { spend } = page();
  assert.equal(spend.deliveryAttemptsTitle(1), "1 execute attempt");
  assert.equal(spend.deliveryAttemptsTitle(3), "3 execute attempts");
});

// ---- the query carries the project identity, not the repo id ----------------------

// The open project: a row whose repo id is `path-abc` and whose project is `o/r`.
function openIdentityRow(shell, row) {
  shell.$store.projects.setProjects([row]);
  shell.$store.projects.setOpen(shell.$store.projects.repoRef(row));
}

test("the Spend read sends the project identity of the open project", async () => {
  const { shell, spend } = page();
  openIdentityRow(shell, { slug: "path-abc", project: "o/r" });
  await withUsage(usageReply(true, {}), async (urls) => {
    await spend.loadSpend();
    assert.match(urls[0], /\/api\/spend\?/u);
    assert.match(urls[0], /project=o%2Fr/u);
    assert.doesNotMatch(urls[0], /path-abc/u);
  });
});

test("the Ledger read sends the project identity of the open project", async () => {
  const { shell, spend } = page();
  openIdentityRow(shell, { slug: "path-abc", project: "o/r" });
  await withUsage(usageReply(true, { records: [] }), async (urls) => {
    await spend.loadLedger();
    assert.match(urls[0], /\/api\/usage\?/u);
    assert.match(urls[0], /project=o%2Fr/u);
    assert.doesNotMatch(urls[0], /path-abc/u);
  });
});

test("a peer project sends the project identity of its fleet row", async () => {
  const { shell, spend } = page();
  const fleetRow = {
    key: "d1/path-abc", daemon_id: "d1", daemon_name: "d", environment: "e", os: "linux",
    peer_state: "reachable", slug: "path-abc", name: "", project: "o/r", path: "", reachable: true,
    branch: null, dirty: null, remote: null, local: false,
  };
  const [row] = fleetRows([fleetRow]).peers;
  openIdentityRow(shell, row);
  await withUsage(usageReply(true, {}), async (urls) => {
    await spend.loadSpend();
    assert.match(urls[0], /project=o%2Fr/u);
    assert.doesNotMatch(urls[0], /path-abc/u);
  });
});
