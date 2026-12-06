// Unit tests for assets/ui/wb-projects-store.ts, the Alpine store `projects`:
// the open project, the list of projects, the fleet, the agents and the live
// sessions. It is built here without Alpine (ADR-0073 D3, D6), as `main.ts`
// builds it for `Alpine.store`; the reads run on a page of the harness, whose
// stores are real.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell, swapFetch } from "./harness.mjs";
import { projectsStore } from "../assets/ui/wb-projects-store.ts";

test("a new store has no open project and no projects", () => {
  const store = projectsStore();
  assert.equal(store.openSlug, null);
  assert.deepEqual(store.projects, []);
  // Each page has its own list.
  assert.notEqual(projectsStore().projects, store.projects);
});

test("setOpen and setProjects are the writers, and the open row is found by its ref", () => {
  const store = projectsStore();
  const local = { slug: "owner/repo", branch: "main" };
  const peer = { key: "01KY/owner/repo", slug: "owner/repo", daemon: "01KY", branch: "dev" };
  store.setProjects([local, peer]);
  assert.equal(store.openProject(), null);
  assert.equal(store.openProjectBranch(), "current");
  // The same slug on a peer is another row.
  store.setOpen(store.repoRef(peer));
  assert.equal(store.openProject(), peer);
  assert.equal(store.openProjectBranch(), "dev");
  assert.equal(store.rowOpen(local), false);
  assert.equal(store.rowOpen(peer), true);
  store.setOpen(null);
  assert.equal(store.openSlug, null);
});

// The branch dialog and the Changes view write a row's git fields only
// through the store.
test("setRowGit sets the git fields it is given on the row, and leaves the others", () => {
  const store = projectsStore();
  const row = { slug: "owner/repo", branch: "main", branches: ["main"], head: { kind: "branch", name: "main" } };
  store.setProjects([row]);
  store.setRowGit(row, { branch: "side" });
  assert.deepEqual(row, { slug: "owner/repo", branch: "side", branches: ["main"], head: { kind: "branch", name: "main" } });
  store.setRowGit(row, { branches: ["main", "new"], branch: "new" });
  assert.deepEqual(row.branches, ["main", "new"]);
  assert.equal(row.branch, "new");
  store.setRowGit(row, { head: { kind: "detached", sha: "abc1234" } });
  assert.deepEqual(row, { slug: "owner/repo", branch: "new", branches: ["main", "new"], head: { kind: "detached", sha: "abc1234" } });
});

const projectRows = (groups) => groups.map((g) => [g.daemon, g.rows.map((r) => r.slug)]);

// The sidebar gives the rows its search keeps; the files and the wake read
// every project. A peer's group comes from the peer list either way.
test("fleetGroups groups the rows it is given, and every project without them", () => {
  const store = projectsStore({ messages: { flash() {} } });
  const local = { slug: "owner/a", branch: "main" };
  const remote = { key: "01KY/owner/b", slug: "owner/b", daemon: "01KY", branch: "main" };
  store.setProjects([local, remote]);
  store.fleetPeers = [{ daemon_id: "01KY", name: "wsl", environment: "WSL: U", state: "reachable" }];
  assert.deepEqual(projectRows(store.fleetGroups([local])), [["", ["owner/a"]], ["01KY", []]]);
  assert.deepEqual(projectRows(store.fleetGroups()), [["", ["owner/a"]], ["01KY", ["owner/b"]]]);
});

// --- the projects, the fleet and the sessions (moved from app.test.mjs, #621) ---

const VISIBLE = { document: { visibilityState: "visible", hasFocus: () => true } };

test("wakePeerFor wakes the daemon of a sleeping peer's row only", () => {
  const state = loadShell().state.$store.projects;
  const peer = "01KY0000000000000000000000";
  const woken = [];
  state.wakePeer = (daemon) => woken.push(daemon);
  let groups = [{ daemon: peer, state: "asleep", nudgeable: true }];
  state.fleetGroups = () => groups;
  state.wakePeerFor(`${peer}/owner/repo`);
  assert.deepEqual(woken, [peer]);
  // CONTROLS: a local row and an awake peer are not woken.
  state.wakePeerFor("owner/repo");
  groups = [{ daemon: peer, state: "online", nudgeable: true }];
  state.wakePeerFor(`${peer}/owner/repo`);
  assert.deepEqual(woken, [peer]);
});

// `/api/repos` carries `head` beside `branch` (#510): a detached HEAD has no
// branch, and the row must still name its commit.
test("loadRepos keeps the head of a detached repo for the row title", async (t) => {
  const { state: shell } = loadShell();
  const state = shell.$store.projects;
  state.loadFleet = () => {};
  state.refreshLive = () => {};
  const row = {
    slug: "o/r",
    path: "/r",
    reachable: true,
    branch: null,
    head: { kind: "detached", sha: "abc1234" },
    dirty: false,
    remote: null,
  };
  swapFetch(t, () => Promise.resolve({ ok: true, json: () => Promise.resolve([row]) }));
  await state.loadRepos();
  assert.equal(state.projects.length, 1);
  assert.equal(shell.rowTitle(state.projects[0]), "o/r · abc1234");
});

test("loadRepos loads the project identity of a row, not its slug", async (t) => {
  const state = loadShell().state.$store.projects;
  state.loadFleet = state.refreshLive = () => {};
  const rows = [{ slug: "path-abc", project: "o/r", path: "/r", reachable: true }];
  swapFetch(t, () => Promise.resolve({ ok: true, json: () => Promise.resolve(rows) }));
  await state.loadRepos();
  assert.equal(state.projects[0].project, "o/r");
});

const projectRow = (slug, remote) => ({ slug, path: "/" + slug, reachable: true, branch: "main", dirty: false, remote });

// The sidebar dot says GitHub only when github.com is the remote's host.
test("loadRepos marks a row github only for a remote hosted on github.com", async (t) => {
  const state = loadShell().state.$store.projects;
  state.loadFleet = () => {};
  state.refreshLive = () => {};
  const rows = [
    projectRow("o/gh", "git@github.com:o/gh.git"),
    projectRow("o/fake", "https://github.com.evil.example/o/fake"),
    projectRow("o/none", null),
  ];
  swapFetch(t, () => Promise.resolve({ ok: true, json: () => Promise.resolve(rows) }));
  await state.loadRepos();
  assert.deepEqual(
    state.projects.map((p) => [p.slug, p.remote]),
    [["o/gh", "github"], ["o/fake", "local"], ["o/none", "local"]],
  );
});

// Answers each fetch with the next reply in `replies` (`{ status, body }`).
function scriptedFetch(t, replies) {
  swapFetch(t, () => {
    const { status, body } = replies.shift() || { status: 500, body: null };
    return Promise.resolve({ ok: status === 200, status, json: () => Promise.resolve(body) });
  });
}

// For the one test that swaps fetch more than once: each swap must end before
// the next starts, which `swapFetch` (restoring at the test's end) cannot do.
function restorableFetch(replies) {
  const realFetch = globalThis.fetch;
  globalThis.fetch = () => { // own: each swap is restored before the next one
    const { status, body } = replies.shift() || { status: 500, body: null };
    return Promise.resolve({ ok: status === 200, status, json: () => Promise.resolve(body) });
  };
  return () => (globalThis.fetch = realFetch); // own: the restore of the swap above
}

test("a failed project read after a good one keeps the list, marked not current", async (t) => {
  const state = loadShell().state.$store.projects;
  state.loadFleet = () => {};
  state.refreshLive = () => {};
  scriptedFetch(t, [
    { status: 200, body: [{ slug: "a/b", path: "/ab", reachable: true }] },
    { status: 500, body: null },
  ]);
  await state.loadRepos();
  await state.loadRepos();
  assert.equal(state.projects.length, 1);
  assert.equal(state.projects[0].slug, "a/b");
  assert.deepEqual(state.readNotices(), [
    `Projects: Read at ${window.Alpine.store("connection").fmtClock(state.reposRead.goodAt)}. Not current: the daemon answered 500`,
  ]);
  scriptedFetch(t, [{ status: 200, body: [{ slug: "a/c", path: "/ac", reachable: true }] }]);
  await state.loadRepos();
  assert.deepEqual(state.readNotices(), []);
  assert.equal(state.projects[0].slug, "a/c");
});

test("a failed first project read is empty and says why", async (t) => {
  const state = loadShell().state.$store.projects;
  state.refreshLive = () => {};
  scriptedFetch(t, [{ status: 500, body: null }]);
  await state.loadRepos();
  assert.deepEqual(state.projects, []);
  assert.deepEqual(state.readNotices(), ["Projects: Could not read: the daemon answered 500"]);
});

test("a failed fleet read after a good one keeps the peers and their rows", async (t) => {
  const state = loadShell().state.$store.projects;
  const fleet = {
    peers: [{ daemon_id: "p1", name: "wsl", environment: "WSL: U", state: "reachable" }],
    repos: [{ key: "p1/o/r", slug: "o/r", daemon_id: "p1", reachable: true }],
  };
  scriptedFetch(t, [
    { status: 200, body: fleet },
    { status: 502, body: null },
  ]);
  await state.loadFleet();
  state.setProjects(state.projects.filter((p) => !p.daemon));
  await state.loadFleet();
  assert.equal(state.fleetPeers.length, 1);
  assert.equal(state.projects.filter((p) => p.daemon === "p1").length, 1);
  assert.deepEqual(state.readNotices(), [
    `Peers: Read at ${window.Alpine.store("connection").fmtClock(state.fleetRead.goodAt)}. Not current: the daemon answered 502`,
  ]);
  scriptedFetch(t, [{ status: 404 }]);
  await state.loadFleet();
  assert.deepEqual(state.readNotices(), [], "an older daemon without fleet support is compatible");
  scriptedFetch(t, [{ status: 200, body: fleet }]);
  await state.loadFleet();
  assert.deepEqual(state.readNotices(), []);
  assert.equal(state.fleetPeers[0].daemon_id, "p1");
});

test("the fleet row marked local stamps its environment, os and name on the local rows", async (t) => {
  const state = loadShell().state.$store.projects;
  state.setProjects([{ slug: "o/a" }, { slug: "o/b" }]);
  scriptedFetch(t, [
    {
      status: 200,
      body: {
        peers: [],
        repos: [{ slug: "o/a", local: true, environment: "WSL: U", os: "linux", daemon_name: "anvil" }],
      },
    },
  ]);
  await state.loadFleet();
  assert.deepEqual(
    state.projects.map((p) => [p.slug, p.env, p.os, p.daemonName]),
    [
      ["o/a", "WSL: U", "linux", "anvil"],
      ["o/b", "WSL: U", "linux", "anvil"],
    ],
  );
});

test("with no local project, the fleet's own entry heads this computer's group", async (t) => {
  const state = loadShell().state.$store.projects;
  state.setProjects([]);
  scriptedFetch(t, [
    {
      status: 200,
      body: {
        peers: [{ daemon_id: "p1", name: "box", environment: "Ubuntu 24.04", state: "reachable" }],
        repos: [{ key: "p1/setup", slug: "setup", daemon_id: "p1", reachable: true }],
        this: { daemon_id: "me", daemon_name: "anvil", environment: "Windows 11", os: "windows" },
      },
    },
  ]);
  await state.loadFleet();
  assert.deepEqual(
    state.fleetGroups().map((g) => [g.environment, g.header, g.rows.map((r) => r.slug)]),
    [
      ["Windows 11", true, []],
      ["Ubuntu 24.04", true, ["setup"]],
    ],
  );
});

test("an unreachable repo is offline, and an offline row that answers again is idle", async (t) => {
  const state = loadShell().state.$store.projects;
  state.loadFleet = () => {};
  state.refreshLive = () => {};
  scriptedFetch(t, [
    { status: 200, body: [{ slug: "a/b", reachable: false }] },
    { status: 200, body: [{ slug: "a/b", reachable: true }] },
    { status: 200, body: [{ slug: "a/b", reachable: true }] },
    { status: 200, body: [{ slug: "a/b", reachable: false }] },
  ]);
  await state.loadRepos();
  assert.equal(state.projects[0].state, "offline");
  await state.loadRepos();
  assert.equal(state.projects[0].state, "idle", "it answers again");
  state.projects[0].state = "running";
  state.projects[0].env = "WSL: U";
  state.projects[0].daemonName = "anvil";
  await state.loadRepos();
  assert.deepEqual(
    [state.projects[0].state, state.projects[0].env, state.projects[0].daemonName],
    ["running", "WSL: U", "anvil"],
    "a row that stays reachable keeps its state and its environment",
  );
  await state.loadRepos();
  assert.equal(state.projects[0].state, "offline", "an unreachable repo is offline, whatever it was");
});

test("a failed session read after a good one keeps the list, marked not current", async (t) => {
  const state = loadShell().state.$store.projects;
  scriptedFetch(t, [
    { status: 200, body: [{ id: 1, repo: "o/r" }] },
    { status: 500, body: null },
  ]);
  await state.refreshLive();
  await state.refreshLive();
  assert.equal(state.liveSessions.length, 1);
  assert.match(state.sessionsError(), /Not current/u);
});

test("two fleet reads close together list each peer row once", async (t) => {
  const state = loadShell().state.$store.projects;
  state.setProjects([{ slug: "a/b", tree: [] }]);
  const fleet = {
    peers: [{ daemon_id: "p1", name: "wsl", environment: "WSL: U", state: "reachable" }],
    repos: [{ key: "p1/o/r", slug: "o/r", daemon_id: "p1", reachable: true }],
  };
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(fleet) }));
  await Promise.all([state.loadFleet(), state.loadFleet()]);
  assert.equal(state.projects.filter((p) => p.daemon === "p1").length, 1);
  assert.equal(state.projects.filter((p) => !p.daemon).length, 1);
});

test("fleet reads asked now share the read in flight, and a later ask reads again", async (t) => {
  const state = loadShell().state.$store.projects;
  state.setProjects([]);
  let reads = 0;
  swapFetch(t, (url) => {
    if (url === "/api/fleet") reads += 1;
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ peers: [], repos: [] }) });
  });
  await Promise.all([state.readFleetNow(), state.readFleetNow(), state.readFleetNow()]);
  assert.equal(reads, 1);
  await state.readFleetNow();
  assert.equal(reads, 2);
});

test("the consoles get the store's fleet read with the fleet", () => {
  let hooks = null;
  const { state: shell, window } = loadShell();
  const state = shell.$store.projects;
  window.WBConsole = { ingestFleet: (_groups, h) => (hooks = h) };
  let asked = 0;
  state.readFleetNow = () => {
    asked += 1;
    return Promise.resolve();
  };
  state.shareFleet();
  hooks.read();
  assert.equal(asked, 1);
});

test("a good fleet read is sent to the files", async (t) => {
  const events = [];
  const state = loadShell({ window: { dispatchEvent: (e) => (events.push(e), true) } }).state.$store.projects;
  const sent = (type) => events.filter((e) => e.type === type).map((e) => e.detail ?? null);
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ peers: [], repos: [] }) }));
  await state.loadFleet();
  assert.deepEqual(sent("workbench:fleet-read"), [null]);
});

test("a project read keeps the peer rows and the live dots until the fleet and the sessions answer", async (t) => {
  const state = loadShell(VISIBLE).state.$store.projects;
  const peer = { key: "d/x", slug: "x", daemon: "d", state: "idle" };
  state.setProjects([{ slug: "a", state: "working", env: "wsl" }, peer]);
  state._fleetRows = [peer];
  // `/api/repos` answers; the fleet and the sessions never do.
  swapFetch(t, (url) =>
    String(url) === "/api/repos"
      ? Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([{ slug: "a", reachable: true }]) })
      : new Promise(() => {}),
  );
  await state.loadRepos({ git: false });
  assert.deepEqual(
    state.projects.map((p) => p.slug),
    ["a", "x"],
    "the peer row stays",
  );
  assert.equal(state.projects[0].state, "working", "the live dot stays");
  assert.equal(state.projects[0].env, "wsl");
});

// ADR-0070 D4: a peer the daemon cannot read lists no project, so the sidebar
// says so instead of showing a fleet with that peer missing.
test("a peer the daemon could not read is named in the sidebar", async (t) => {
  const state = loadShell(VISIBLE).state.$store.projects;
  state.setProjects([]);
  scriptedFetch(t, [
    {
      status: 200,
      body: {
        peers: [
          { daemon_id: "ok", state: "online" },
          { daemon_id: "malformed:/p/peers", state: "malformed", name: "/p/peers", diagnosis: "cannot list /p/peers: access denied" },
        ],
        repos: [],
      },
    },
  ]);
  await state.loadFleet();
  assert.equal(state.fleetRejectNote, "Could not read a peer: cannot list /p/peers: access denied");
  // NEGATIVE CONTROL: a fleet with no bad peer says nothing.
  assert.equal(state.fleetRejectText([{ state: "online" }]), "");
});

// The update button of an SSH host: install, then add again so the saved
// descriptor reads the host anew. A failed install adds nothing.
test("updatePeer installs on the host, adds it again, and stops at a failure", async () => {
  const { state: shell, window } = loadShell();
  const state = shell.$store.projects;
  const peer = "01TUNNELPEER0000000000000A";
  state.fleetPeers = [
    { daemon_id: peer, name: "vps", state: "version-mismatch", tunnel: true, destination: "me@vps", identity_file: "/k" },
  ];
  const calls = [];
  let installCode = 0;
  window.WBDaemon = {
    spawn: (verb, payload, onStatus) => {
      calls.push({ verb, payload });
      if (verb === "host.install" && installCode !== 0) {
        onStatus({ status: "output", chunk: JSON.stringify({ event: "failed", kind: "other", message: "no disk" }) + "\n" });
      }
      onStatus({ status: "exited", code: verb === "host.install" ? installCode : 0 });
      return 1;
    },
  };
  let reloads = 0;
  state.loadRepos = () => {
    reloads++;
  };
  const payload = { destination: "me@vps", name: "vps", identity: "/k" };
  assert.equal(await state.updatePeer(peer), true);
  assert.deepEqual(calls, [
    { verb: "host.install", payload },
    { verb: "host.add", payload },
  ]);
  assert.equal(reloads, 1);
  assert.deepEqual(state.updating, {});

  calls.length = 0;
  installCode = 1;
  assert.equal(await state.updatePeer(peer), false);
  assert.deepEqual(calls.map((c) => c.verb), ["host.install"]);
  assert.equal(reloads, 1);
});

test("a fleet read lists each peer repo as a row of its daemon", async (t) => {
  const state = loadShell().state.$store.projects;
  state.setProjects([{ slug: "o/a" }]);
  const peerRepo = {
    key: "d2/o/p",
    slug: "o/p",
    reachable: false,
    remote: "https://github.com/o/p.git",
    daemon_id: "d2",
    daemon_name: "vps",
    environment: "Linux",
    os: "linux",
    peer_state: "online",
  };
  scriptedFetch(t, [{ status: 200, body: { peers: [], repos: [peerRepo] } }]);
  await state.loadFleet();
  const row = state.projects.find((p) => p.key === "d2/o/p");
  assert.deepEqual(
    [row.name, row.path, row.branch, row.state, row.remote, row.remoteUrl, row.daemon, row.daemonName, row.env, row.os, row.peerState],
    ["o/p", "", "", "offline", "github", "https://github.com/o/p.git", "d2", "vps", "Linux", "linux", "online"],
  );
  assert.deepEqual(
    state.projects.map((p) => p.slug),
    ["o/a", "o/p"],
  );
});

// `POST /api/fleet/nudge` answered by `replies`, and the flash line recorded.
async function wake(replies) {
  const { state: shell } = loadShell();
  const state = shell.$store.projects;
  const flashed = [];
  shell.$store.modals.flash = (text) => flashed.push(text);
  const reloads = [];
  state.loadRepos = () => Promise.resolve(reloads.push("repos"));
  const restore = restorableFetch(replies);
  try {
    return { woke: await state.wakePeer("d2"), flashed, reloads };
  } finally {
    restore();
  }
}

test("a wake that leaves the peer usable reads the projects again", async () => {
  const got = await wake([{ status: 200, body: { nudged: true, ready: true } }]);
  assert.deepEqual(got, { woke: true, flashed: [], reloads: ["repos"] });
});

test("a wake that fails says the daemon's own reason, or that the peer did not answer", async () => {
  const notReady = await wake([{ status: 200, body: { nudged: true, ready: false, diagnosis: "WSL: Ubuntu is stopped" } }]);
  assert.deepEqual(notReady, { woke: false, flashed: ["Could not wake the peer: WSL: Ubuntu is stopped."], reloads: [] });
  const refused = await wake([{ status: 404, body: { error: "no such peer" } }]);
  assert.deepEqual(refused.flashed, ["Could not wake the peer: no such peer."]);
  const silent = await wake([{ status: 200, body: { nudged: true, ready: false } }]);
  assert.deepEqual(silent.flashed, ["Could not wake the peer: the peer did not answer."]);
});

test("the no-project notice shows only when the list is empty, loaded and not failed", () => {
  const store = projectsStore();
  assert.equal(store.noProjectNotice(), true);
  store.reposLoading = true;
  assert.equal(store.noProjectNotice(), false);
  store.reposLoading = false;
  store.reposError = "the daemon answered 401";
  assert.equal(store.noProjectNotice(), false);
  store.reposError = "";
  store.setProjects([{ slug: "owner/repo", branch: "main" }]);
  assert.equal(store.noProjectNotice(), false);
});
