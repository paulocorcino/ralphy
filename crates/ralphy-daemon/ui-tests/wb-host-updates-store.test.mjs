// The Update button of a host row (assets/ui/wb-host-updates-store.ts): the page shows the update
// job of the daemon and sends the answers, and keeps no state of its own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadShell, partMarkup, swapFetch } from "./harness.mjs";

const MAC = { daemon_id: "mac-id", name: "mac", update: "older" };

// The component on a page whose daemon answers with the job of `current`.
function rows(t, current) {
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(current) }));
  const { state: shell, window } = loadShell();
  globalThis.window = window;
  const scope = shell.$store.hostUpdates;
  const sent = [];
  const reply = {};
  const replies = { "host.update": fixture("host.update"), "host.update.stop": fixture("host.update.stop") };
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
  const next = async (phase, more = {}) => {
    const host = { ...fixture("api-updates").job.hosts[0], ...more, phase };
    const active = !["done", "failed", "cancelled"].includes(phase);
    current.job = { ...fixture("api-updates").job, active, hosts: [host] };
    await scope.read();
  };
  return { scope, sent, reply, next, reloads: () => reloads };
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
  assert.equal(scope.textFor(MAC), "1 runs.");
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
  assert.equal(scope.textFor(MAC), "mac changes from Ralphy rc.29 to rc.30.");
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
  await next("failed", { why: "no space on mac" });
  assert.equal(scope.textFor(MAC), "No space on mac.");
  assert.equal(scope.failed(MAC), true);
});

test("the push that says that the job changed has no fields", () => {
  assert.deepEqual(fixture("updates.dirty"), {});
});

test("a refused request says why in the row of its host", async (t) => {
  const { scope, reply } = rows(t, { job: null });
  Object.assign(reply, { status: "error", message: "another host is being updated" });
  await scope.start(MAC);
  assert.match(scope.textFor(MAC), /another host is being updated/u);
  assert.equal(scope.failed(MAC), true);
});

test("the markup of a host row uses the methods of the store", (t) => {
  const { scope } = rows(t, { job: null });
  const markup = partMarkup("wb-hosts-dialog.part.html");
  for (const name of ["offered", "start", "agree", "cancel"]) {
    assert.ok(markup.includes(`"$store.hostUpdates.${name}(h)"`), name);
    assert.equal(typeof scope[name], "function");
  }
});
