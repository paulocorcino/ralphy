// The Update button of a host row (assets/ui/wb-hosts-update.ts): the page shows the update
// job of the daemon and sends the answers, and keeps no state of its own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, partMarkup, swapFetch } from "./harness.mjs";

const MAC = { daemon_id: "mac-id", name: "mac", update: "older" };

// The component on a page whose daemon answers with the job of `current`.
function rows(t, current) {
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(current) }));
  const { scope, shell, window } = loadComponent("wbHostUpdates");
  const sent = [];
  const reply = { status: "ok" };
  window.WBDaemon = {
    observe: (verb, payload) => {
      sent.push([verb, payload]);
      return Promise.resolve(reply);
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
    await scope.readUpdates();
  };
  return { scope, sent, reply, next, reloads: () => reloads };
}

test("a host that is behind has the button while no update runs", async (t) => {
  const { scope, next } = rows(t, { job: null });
  await scope.readUpdates();
  const offered = ["older", "unknown", "same", "newer", undefined].map((update) =>
    scope.canUpdateHost({ ...MAC, update }),
  );
  assert.deepEqual(offered, [true, true, false, false, false]);
  assert.equal(scope.hostUpdateShown(MAC), false);
  await next("preparing");
  assert.equal(scope.canUpdateHost({ ...MAC, daemon_id: "other" }), false);
});

test("the question of the daemon is answered with the id of its job", async (t) => {
  const { scope, sent, next } = rows(t, { job: null });
  await scope.startHostUpdate(MAC);
  await next("asking");
  assert.equal(scope.hostUpdateAsks(MAC), true);
  assert.equal(scope.hostUpdateText(MAC), "1 runs.");
  assert.deepEqual(scope.hostUpdateInforms(MAC), ["It moves."]);
  assert.equal(scope.hostUpdateShown({ ...MAC, daemon_id: "other" }), false);
  await scope.agreeToHostUpdate(MAC);
  await scope.refuseHostUpdate(MAC);
  assert.deepEqual(sent, [
    ["host.update", { hosts: ["mac-id"] }],
    ["host.update", { agree: "<id>" }],
    ["host.update.stop", { job: "<id>" }],
  ]);
  await next("asking", { asks: null });
  assert.equal(scope.hostUpdateText(MAC), "Mac changes from Ralphy rc.29 to rc.30.");
});

test("the end of the update reads the versions again and says how it ended", async (t) => {
  const { scope, next, reloads } = rows(t, { job: null });
  await next("done");
  assert.equal(scope.hostUpdateShown(MAC), false, "an update that ended before this page opened");
  await next("changing", { note: "Changing Ralphy on mac." });
  assert.equal(scope.hostUpdateText(MAC), "Changing Ralphy on mac.");
  assert.equal(reloads(), 0);
  await next("done");
  assert.deepEqual([scope.hostUpdateText(MAC), reloads()], ["Updated.", 1]);
  await next("failed", { reason: "no space on mac" });
  assert.equal(scope.hostUpdateText(MAC), "No space on mac.");
  assert.equal(scope.hostUpdateFailed(MAC), true);
});

test("a refused request says why in the row of its host", async (t) => {
  const { scope, reply } = rows(t, { job: null });
  Object.assign(reply, { status: "error", message: "another host is being updated" });
  await scope.startHostUpdate(MAC);
  assert.match(scope.hostUpdateText(MAC), /another host is being updated/u);
  assert.equal(scope.hostUpdateFailed(MAC), true);
});

test("the markup of a host row uses the members of the component", (t) => {
  const { scope } = rows(t, { job: null });
  const markup = partMarkup("wb-hosts-dialog.part.html");
  for (const name of ["canUpdateHost", "startHostUpdate", "agreeToHostUpdate", "refuseHostUpdate"]) {
    assert.ok(markup.includes(`"${name}(h)"`), name);
    assert.equal(typeof scope[name], "function");
  }
});
