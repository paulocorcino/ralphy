// The Update button of a host row (assets/ui/wb-host-updates-store.ts): the page shows the update
// job of the daemon and sends the answers, and keeps no state of its own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadShell, partMarkup, swapFetch } from "./harness.mjs";

const MAC = { daemon_id: "mac-id", name: "mac", update: "older" };

// The component on a page whose daemon answers with the job of `current`.
function rows(t, current) {
  swapFetch(t, () =>
    Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(current) }),
  );
  const { state: shell, window } = loadShell();
  globalThis.window = window;
  const scope = shell.$store.hostUpdates;
  const sent = [];
  const reply = {};
  const replies = {
    "host.update": fixture("host.update"),
    "host.update.stop": fixture("host.update.stop"),
  };
  window.WBDaemon = {
    observe: (verb, payload) => {
      sent.push([verb, payload]);
      return Promise.resolve({ ...replies[verb], ...reply });
    },
  };
  let reloads = 0;
  shell.$store.projects.loadRepos = () => {
    reloads += 1;
    return Promise.resolve();
  };
  const next = async (phase, more = {}, job = {}) => {
    const host = { ...fixture("api-updates").job.hosts[0], ...more, phase };
    const active = !["done", "failed", "cancelled", "skipped"].includes(phase);
    current.job = { ...fixture("api-updates").job, active, hosts: [host], ...job };
    await scope.read();
  };
  return { scope, sent, reply, next, shell, window, reloads: () => reloads };
}

test("a host that is behind has the button while no update runs", async (t) => {
  const { scope, next } = rows(t, { job: null });
  await scope.read();
  const offered = ["older", "unknown", "same", "newer", undefined].map((update) =>
    scope.offered({ ...MAC, update }),
  );
  assert.deepEqual(offered, [true, true, false, false, false]);
  assert.equal(scope.shown(MAC), false);
  await next("preparing");
  assert.equal(scope.offered({ ...MAC, daemon_id: "other" }), false);
});

test("the question of the daemon is answered with the id of its job", async (t) => {
  const { scope, sent, next } = rows(t, { job: null });
  await scope.start(MAC);
  await next("asking");
  assert.equal(scope.asks(MAC), true);
  assert.equal(scope.textFor(MAC), "Update mac from rc.29 to rc.30? 1 runs.");
  assert.deepEqual(scope.informs(MAC), ["It moves."]);
  assert.equal(scope.shown({ ...MAC, daemon_id: "other" }), false);
  await scope.agree(MAC);
  await scope.cancel(MAC);
  assert.equal(scope.failed(MAC), false);
  assert.deepEqual(sent, [
    ["host.update", { hosts: ["mac-id"] }],
    ["host.update", { agree: "<id>" }],
    ["host.update.stop", { job: "<id>" }],
  ]);
  await next("asking", { asks: null });
  assert.equal(scope.textFor(MAC), "Update mac from rc.29 to rc.30?");
});

test("the end of the update reads the versions again and says how it ended", async (t) => {
  const { scope, next, reloads } = rows(t, { job: null });
  await next("done");
  assert.equal(scope.shown(MAC), false, "an update that ended before this page opened");
  await next("changing", { note: "Changing Ralphy on mac." });
  assert.equal(scope.textFor(MAC), "Changing Ralphy on mac.");
  assert.equal(reloads(), 0);
  await next("done");
  assert.deepEqual([scope.textFor(MAC), reloads()], ["Updated.", 1]);
  await next("failed", { why: "cannot connect to mac", detail: "ssh: timed out" });
  assert.equal(scope.textFor(MAC), "Cannot connect to mac.");
  assert.equal(scope.detailFor(MAC), "ssh: timed out");
  assert.equal(scope.failed(MAC), true);
});

// The timers of the page that did not fire, by id.
function timers(window) {
  const waiting = new Map();
  let id = 0;
  window.setTimeout = (run, ms) => {
    id += 1;
    waiting.set(id, { run, ms });
    return id;
  };
  window.clearTimeout = (which) => waiting.delete(which);
  const fire = () => {
    const all = [...waiting.values()];
    waiting.clear();
    for (const { run } of all) run();
    return all.map(({ ms }) => ms);
  };
  return fire;
}

test("the end of an update goes away after 5 s in the open dialog", async (t) => {
  const { scope, next, window } = rows(t, { job: null });
  const fire = timers(window);
  const kept = new Map();
  globalThis.localStorage = {
    getItem: (key) => kept.get(key) ?? null,
    setItem: (key, value) => kept.set(key, value),
  };
  t.after(() => delete globalThis.localStorage);
  const failure = { why: "cannot connect to mac", detail: "ssh: timed out" };
  await next("changing");
  await next("failed", failure);
  assert.deepEqual(fire(), [], "the dialog is closed: nobody saw it");
  scope.opened();
  assert.equal(scope.textFor(MAC), "Cannot connect to mac.");
  document.hidden = true;
  assert.deepEqual(fire(), [5_000]);
  document.hidden = false;
  assert.equal(scope.failed(MAC), true, "the page was in the background");
  fire();
  assert.deepEqual([scope.textFor(MAC), scope.detailFor(MAC), scope.failed(MAC)], ["", "", false]);
  const reloaded = rows(t, { job: scope.job });
  await reloaded.scope.read();
  assert.equal(reloaded.scope.job.id, "<id>");
  assert.equal(reloaded.scope.textFor(MAC), "", "a reload does not show it again");
  // The shell of the reload is the page now.
  await reloaded.next("changing", { note: "Changing Ralphy on mac." }, { id: "second" });
  reloaded.scope.opened();
  reloaded.scope.leaveEnd();
  assert.equal(reloaded.scope.textFor(MAC), "Changing Ralphy on mac.", "an update at work stays");
  await reloaded.next("failed", failure, { id: "second" });
  assert.equal(reloaded.scope.textFor(MAC), "Cannot connect to mac.", "its end is new");
  reloaded.scope.closed();
  reloaded.scope.opened();
  assert.equal(reloaded.scope.textFor(MAC), "", "closing the dialog ends it for good");
});

test("the push that says that the job changed has no fields", () => {
  assert.deepEqual(fixture("updates.dirty"), {});
});

const PAIR = [
  { daemon_id: "mac-id", name: "mac", update: "same" },
  { daemon_id: "vps-id", name: "vps", update: "older" },
];

test("Update all is offered for two computers, and this one is the first of them", async (t) => {
  const { scope, sent, shell, next } = rows(t, { job: null });
  const { release } = shell.$store.release;
  release.can_update = false;
  assert.equal(scope.allOffered(PAIR), false, "one host is behind");
  assert.equal(
    scope.allOffered([...PAIR, { ...MAC, update: "unknown" }]),
    false,
    "that one always asks",
  );
  assert.equal(scope.allOffered([...PAIR, MAC]), true);
  release.can_update = true;
  assert.equal(scope.allOffered([PAIR[0]]), true, "the host gets the new version of this computer");

  shell.$store.projects.refreshLive = () => Promise.resolve();
  shell.$store.projects.liveSessions = [{ daemon_id: "here" }];
  await scope.openAll();
  assert.equal(scope.allOffered(PAIR), false);
  assert.equal(
    scope.allText(PAIR),
    "Update this computer and 2 hosts (mac, vps)? This closes 1 console here.",
  );
  await scope.startAll(PAIR);
  await next("waiting", {}, { all: true, this: { phase: "changing", why: null } });
  assert.match(scope.allText(PAIR), /^Updating this computer/u);
  assert.equal(scope.canStop(PAIR), true);
  await scope.stopAll();
  await next("changing", {}, { all: true, stop: true });
  assert.deepEqual(
    [scope.canStop(PAIR), scope.allText(PAIR)],
    [false, "Stopping after this host."],
  );
  assert.deepEqual(sent, [
    ["host.update", { hosts: ["mac-id", "vps-id"], all: true, this: true }],
    ["host.update.stop", { job: "<id>" }],
  ]);
});

test("a skipped host and a computer that went back say why", async (t) => {
  const { scope, next } = rows(t, { job: null });
  await next("skipped", { asks: "2 consoles close" }, { all: true });
  assert.equal(scope.textFor(MAC), "Skipped. Click Update on this host to answer.");
  await next("skipped", { asks: null, why: "no answer from mac" }, { all: true });
  assert.equal(scope.textFor(MAC), "Skipped. No answer from mac.");
  await next("cancelled", {}, { all: true, this: { phase: "failed", why: "it did not start" } });
  assert.equal(
    scope.allText([]),
    "This computer was not updated. No host was changed. It did not start.",
  );
  assert.match(scope.allLook(), /side-error/u);
});

test("a refused request says why in the row of its host", async (t) => {
  const { scope, reply, window } = rows(t, { job: null });
  Object.assign(reply, { status: "error", message: "another host is being updated" });
  await scope.start(MAC);
  assert.match(scope.textFor(MAC), /another host is being updated/u);
  assert.equal(scope.failed(MAC), true);
  const fire = timers(window);
  scope.opened();
  await scope.startAll([MAC]);
  assert.match(scope.allText([MAC]), /another host is being updated/u);
  assert.equal(scope.shown(MAC), false, "the refusal is about the list");
  fire();
  assert.equal(scope.allText([MAC]), "");
});

test("a second click and an older reply change nothing", async (t) => {
  const { scope, sent, reply, next } = rows(t, { job: null });
  const first = scope.start(MAC);
  await Promise.all([first, scope.start(MAC)]);
  assert.equal(sent.length, 1);

  Object.assign(reply, { status: "error", message: "another host is being updated" });
  await scope.start(MAC);
  assert.equal(scope.failed(MAC), true);
  await next("preparing");
  assert.equal(scope.failed(MAC), false, "the refusal was about an earlier step");

  const answers = [];
  globalThis.fetch = () =>
    new Promise((resolve) => {
      answers.push(resolve);
    });
  const reads = [scope.read(), scope.read()];
  const { job } = fixture("api-updates");
  const answer = (at, id) => {
    const body = { job: { ...job, id } };
    answers[at]({ ok: true, status: 200, json: () => Promise.resolve(body) });
  };
  answer(1, "new");
  await reads[1];
  answer(0, "old");
  await reads[0];
  assert.equal(scope.job.id, "new");
});

test("the update of a host that was removed here can be stopped", async (t) => {
  const { scope, next } = rows(t, { job: null });
  await next("asking");
  assert.equal(scope.canStop([MAC]), false, "its row has Cancel");
  assert.equal(scope.allText([MAC]), "");
  assert.equal(scope.canStop([]), true);
  assert.equal(scope.allText([]), "The update of mac is not finished.");
});

test("the markup of a host row uses the methods of the store", (t) => {
  const { scope } = rows(t, { job: null });
  const markup = partMarkup("wb-hosts-dialog.part.html");
  for (const name of ["offered", "start", "agree", "cancel"]) {
    assert.ok(markup.includes(`"$store.hostUpdates.${name}(h)"`), name);
    assert.equal(typeof scope[name], "function");
  }
});
