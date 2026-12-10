// The first read of the project list (wb-projects-store.ts `loadRepos`): the
// repos and the fleet are asked together, and the list shows once both are
// in, so the local rows, the peers and the names come in one paint.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell, swapFetch } from "./harness.mjs";
import { FIRST_LIST_WAIT_MS } from "../assets/ui/wb-projects-fleet.ts";

const LOCAL = { id: "o/local", path: "/l", reachable: true, branch: "main", dirty: false };
const FLEET = {
  peers: [{ daemon_id: "01KY", name: "wsl", environment: "WSL: U", state: "reachable" }],
  repos: [
    { id: "o/local", local: true, environment: "Windows", os: "windows", daemon_name: "box" },
    { key: "01KY/o/peer", id: "o/peer", path: "/p", daemon_id: "01KY", reachable: true },
  ],
};

const pathOf = (url) => new URL(String(url), "http://daemon").pathname;

// Each fetch waits until the test answers its path.
function heldFetch(t) {
  const held = new Map();
  const calls = swapFetch(
    t,
    (url) =>
      new Promise((resolve) => {
        held.set(pathOf(url), resolve);
      }),
  );
  const answer = (path, body) =>
    held.get(path)({ ok: true, status: 200, json: () => Promise.resolve(body) });
  return { asked: () => calls.map((c) => pathOf(c.url)), answer };
}

// Lets every reply already given run to its end.
async function settle() {
  for (let i = 0; i < 5; i++) {
    await new Promise((resolve) => {
      setImmediate(resolve);
    });
  }
}

function projectsOf(t) {
  const state = loadShell().state.$store.projects;
  state.refreshLive = () => {};
  return { state, fetches: heldFetch(t) };
}

const rows = (state) => state.projects.map((p) => [p.slug, p.daemon ?? "", p.env]);

test("a project read asks for the fleet before the repos answer", async (t) => {
  const { state, fetches } = projectsOf(t);
  void state.loadRepos();
  await settle();
  assert.deepEqual(fetches.asked(), ["/api/repos", "/api/fleet"]);
});

test("the first project list shows once the fleet is in, with every row", async (t) => {
  const { state, fetches } = projectsOf(t);
  const done = state.loadRepos();
  fetches.answer("/api/repos", [LOCAL]);
  await settle();
  assert.equal(state.listWaiting(), true);
  assert.equal(state.shownCount(), "");
  fetches.answer("/api/fleet", FLEET);
  await done;
  assert.equal(state.listWaiting(), false);
  assert.equal(state.shownCount(), "2");
  assert.deepEqual(rows(state), [
    ["o/local", "", "Windows"],
    ["o/peer", "01KY", ""],
  ]);
});

test("a later project read keeps the list shown and does not wait for the fleet", async (t) => {
  const { state, fetches } = projectsOf(t);
  state.listReady = true;
  let ended = false;
  void state.loadRepos().then(() => (ended = true));
  fetches.answer("/api/repos", [LOCAL]);
  await settle();
  assert.equal(ended, true);
  assert.equal(state.listWaiting(), false);
});

test("the first project list shows its local rows when the fleet is late", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { state, fetches } = projectsOf(t);
  const done = state.loadRepos();
  fetches.answer("/api/repos", [LOCAL]);
  await settle();
  assert.equal(state.listWaiting(), true);
  t.mock.timers.tick(FIRST_LIST_WAIT_MS);
  await done;
  assert.equal(state.listWaiting(), false);
  assert.deepEqual(rows(state), [["o/local", "", ""]]);
  // The fleet that answers late still adds its rows.
  fetches.answer("/api/fleet", FLEET);
  await settle();
  assert.equal(state.projects.length, 2);
});
