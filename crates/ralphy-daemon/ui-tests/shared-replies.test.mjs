// The real JS folds run on the replies Rust tests wrote to `fixtures/`
// (ADR-0070 Compliance, shared replies). A field renamed on either side fails
// here: the Rust test rewrites the file only with UPDATE_GOLDEN=1, and then
// this file reads the new name.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell } from "./harness.mjs";
import * as WBHosts from "../assets/ui/wb-hosts.ts";
import { WBChanges } from "../assets/ui/wb-changes.ts";
import { WBFail } from "../assets/ui/wb-fail.ts";
import { WBAddProject } from "../assets/ui/wb-add-project.ts";
import { uploadsStore } from "../assets/ui/wb-uploads-store.ts";

const NOW = Date.parse("2026-07-03T12:00:00Z");

test("changes.list: the change-set fold reads every row the CLI wrote", () => {
  const reply = fixture("changes.list");
  const folded = WBChanges.fold(reply);
  assert.ok(folded.count > 0, "the fixture holds a change");
  assert.equal(folded.count, reply.changes.changes.length);
  assert.deepEqual(
    folded.entries.map((e) => e.path),
    reply.changes.changes.map((r) => r.path),
  );
  assert.equal(folded.entries[0].status, "added");
  assert.equal(folded.entries[0].indexStatus, reply.changes.changes[0].index_status);
  assert.equal(folded.entries[0].worktreeStatus, reply.changes.changes[0].worktree_status);
});

test("sync.status: the sync fold reads branch, upstream and counts", () => {
  const s = WBChanges.foldSync(fixture("sync.status"), NOW);
  assert.equal(s.state, "tracking");
  assert.equal(s.branch, "main");
  assert.equal(s.upstream, "origin/main");
  assert.equal(s.ahead, 1);
  assert.equal(s.behind, 1);
  assert.equal(s.lastFetch, "<last_fetch>");
});

test("sync.status: a detached HEAD shows its sha", () => {
  const s = WBChanges.foldSync(fixture("sync.status--detached"), NOW);
  assert.equal(s.state, "detached");
  assert.equal(s.branch, "<sha>");
});

test("sync.status: no upstream is its own state", () => {
  const s = WBChanges.foldSync(fixture("sync.status--no-upstream"), NOW);
  assert.equal(s.state, "no-upstream");
  assert.equal(s.counts, "");
});

test("board.list: every board row keeps the fields the board shows", () => {
  const { scope: state } = loadComponent("wbBoard");
  const rows = fixture("board.list").board.issues;
  assert.ok(rows.some((r) => r.assignees.length > 0), "a row with assignees");
  assert.ok(rows.some((r) => r.blocked_by.length > 0), "a row with blockers");
  assert.deepEqual(
    rows.map((r) => state.boardRowToIssue(r).number),
    [8, 7, 50, 30, 32, 99],
  );
  const closed = state.boardRowToIssue(rows.find((r) => r.state === "closed"));
  assert.equal(closed.reason, "not_planned");
  for (const row of rows) {
    const i = state.boardRowToIssue(row);
    assert.equal(i.title, row.title);
    assert.deepEqual(i.assignees, row.assignees);
    assert.deepEqual(i.blockedBy, row.blocked_by);
    assert.equal(i.created, row.created);
    assert.equal(i.updated, row.updated);
    assert.equal(i.state, row.state);
    assert.deepEqual(i.labels, row.labels);
  }
});

test("issue.show: the issue view takes the body and comments of the reply", async () => {
  const loaded = loadShell();
  const { scope: state } = loadComponent("wbBoard", { from: loaded });
  const reply = fixture("issue.show");
  assert.ok(reply.issue.body.length > 0, "the fixture holds a body");
  loaded.window.WBDaemon.observe = () => Promise.resolve(reply);
  loaded.state.$store.modals.flash = () => {};
  state.$store.projects.setOpen("o/r");
  state.kanbanSel = reply.issue.number;
  loaded.state.$store.board.boardIssues["o/r"] = [state.boardRowToIssue({ number: reply.issue.number })];
  await state.loadIssueDetail(reply.issue.number);
  const row = loaded.state.$store.board.boardIssues["o/r"][0];
  assert.equal(state.issueError, null);
  assert.equal(row.body, reply.issue.body);
  assert.deepEqual(row.comments, reply.issue.comments);
  assert.deepEqual(row.blockedBy, reply.issue.blocked_by);
});

test("host.aliases: picking an alias fills the host form from the reply", () => {
  const H = WBHosts;
  let s = H.next(H.initial(), { type: "aliases", aliases: fixture("host.aliases").aliases });
  s = H.next(s, { type: "pick", alias: "lab" });
  assert.equal(s.alias, "lab");
  assert.equal(s.address, "10.0.0.5");
  assert.equal(s.user, "deploy");
  assert.equal(s.port, "2222");
});

test("host.key: an unknown key moves the form to the identity step", () => {
  const H = WBHosts;
  const key = fixture("host.key").key;
  const s = H.next(H.initial(), { type: "key", key });
  assert.equal(s.step, "identity");
  assert.deepEqual(s.keys, key.keys);
  assert.ok(s.keys[0].fingerprint.startsWith("SHA256:"));
});

test("project.remove: the unknown-repo refusal has its own cause", () => {
  const said = WBFail.failed(
    fixture("project.remove--unknown-repo"),
    "Could not remove the project: the daemon gave no reason.",
  );
  assert.equal(said, "Could not remove the project: the project is not in the list.");
});

test("project.remove: the unknown-repo refusal means the project is already gone", async () => {
  const { state, window } = loadShell();
  window.WBDaemon.observe = () => Promise.resolve(fixture("project.remove--unknown-repo"));
  const flashed = [];
  state.$store.modals.flash = (m) => flashed.push(m);
  state.$store.modals.askConfirm = () => Promise.resolve(true);
  state.$store.projects.loadRepos = () => {};
  const p = { slug: "nope/gone" };
  state.$store.projects.setProjects([p, { slug: "o/r" }]);
  await state.removeProject(p);
  assert.deepEqual(
    state.$store.projects.projects.map((x) => x.slug),
    ["o/r"],
  );
  assert.deepEqual(flashed, []);
});

test("dir.list: the dialog fold reads the entry bits the daemon wrote", () => {
  const P = WBAddProject;
  let s = P.next(P.initial(), { type: "open" });
  s = P.next(s, { type: "text", text: "<path>/peer-repo", peers: [] });
  s = P.next(s, { type: "sent", seq: 1 });
  s = P.next(s, { type: "reply", seq: 1, reply: fixture("dir.list") });
  assert.deepEqual(P.entries(s).map((e) => e.name), ["peer-repo"]);
  assert.deepEqual(P.primary(s), { label: "Already in Projects", disabled: true });
});

test("session-end--refused: a refused launch shows the daemon's own words", () => {
  const { window } = loadShell();
  const end = fixture("session-end--refused");
  assert.equal(
    window.WBConsole.endNotice(end.reason, end.message),
    `[could not start: ${end.message}]`,
  );
});

test("file.upload: the reply to the last part marks the file done at the daemon's path", async () => {
  const done = fixture("file.upload");
  const s = uploadsStore({ messages: { flash: () => {} }, send: () => Promise.resolve(done) });
  await s.add([{ file: new File([new Uint8Array(3)], "up.bin"), repo: "o/r", folder: "", onConflict: "fail" }]);
  assert.deepEqual(
    s.items.map((i) => [i.state, i.path]),
    [["done", done.path]],
  );
});

test("changes.commit--nothing-staged: the failure is read before the message", () => {
  const reply = fixture("changes.commit--nothing-staged");
  reply.message = "something else";
  assert.equal(
    WBFail.failed(reply, "Could not commit: x."),
    "Could not commit: nothing is staged. Stage a file first.",
  );
});

test("changes.untrack--not-tracked: the failure names the file git does not track", () => {
  assert.equal(
    WBFail.failed(fixture("changes.untrack--not-tracked"), "Could not stop tracking: x."),
    "Could not stop tracking: git does not track config/app.env.",
  );
});

const NEIGHBOR_KEYS = ["avatar", "name", "port"];

test("api-neighbor: the card holds a name, an avatar and a port", () => {
  const card = fixture("api-neighbor");
  assert.deepEqual(Object.keys(card).toSorted(), NEIGHBOR_KEYS);
  assert.equal(typeof card.name, "string");
  assert.equal(typeof card.avatar, "string");
});

test("api-neighbors: the list holds cards of a name, an avatar and a port", () => {
  const reply = fixture("api-neighbors");
  assert.ok(Array.isArray(reply.neighbors));
  assert.ok(reply.neighbors.length > 0, "the fixture lists a neighbor");
  for (const n of reply.neighbors) {
    assert.deepEqual(Object.keys(n).toSorted(), NEIGHBOR_KEYS);
    assert.equal(typeof n.name, "string");
  }
});

test("api-consoles: each console carries its process summary and, for one, its rows", () => {
  const reply = fixture("api-consoles");
  assert.equal(reply.mode, "job");
  assert.ok(reply.consoles.length > 0, "the fixture lists a console");
  for (const c of reply.consoles) {
    assert.equal(typeof c.id, "number");
    assert.equal(typeof c.processes.count, "number");
    assert.equal(c.processes.mode, reply.mode);
    for (const row of c.rows) {
      assert.equal(typeof row.pid, "number");
      assert.ok(["agent", "work"].includes(row.kind), row.kind);
    }
  }
});

test("api-containers--fleet: a daemon with no known engine has a state that says why", () => {
  const { daemons } = fixture("api-containers--fleet");
  assert.deepEqual(
    daemons.map((row) => [row.state, row.engines.length]),
    [
      ["on", 1],
      ["on", 1],
      ["no-answer", 0],
      ["needs-update", 0],
      ["newer", 0],
      ["token-refused", 0],
    ],
  );
  assert.deepEqual(daemons[1].also_here, [daemons[0].engines[0].id]);
});

test("containers-dirty: the frame names the daemon and the engine to read again", () => {
  const frame = fixture("containers-dirty");
  assert.deepEqual(Object.keys(frame).toSorted(), ["daemon", "engine"]);
  assert.equal(typeof frame.daemon, "string");
  assert.equal(typeof frame.engine, "string");
});

test("containers-load: a number that is not known yet is null", () => {
  const { daemon, at_ms, engines } = fixture("containers-load");
  assert.equal(typeof daemon, "string");
  assert.equal(typeof at_ms, "number");
  const [first, second] = engines[0].containers;
  for (const [key, value] of Object.entries(second)) {
    assert.equal(typeof value, key === "id" ? "string" : "number", key);
  }
  assert.equal(first.cpu, null);
  assert.equal(typeof first.memory, "number");
});

test("api-containers-detail: a value that may not be shown is a mark", () => {
  const { state, container } = fixture("api-containers-detail");
  assert.equal(state, "ready");
  assert.deepEqual(container.command.arguments, { masked: true });
  for (const { name, value } of container.environment) {
    assert.equal(typeof name, "string");
    if (value !== null) assert.deepEqual(value, { masked: true }, name);
  }
});

test("api-containers-origin: a file is a project and a path inside it", () => {
  const origin = fixture("api-containers-origin");
  assert.equal(origin.state, "ready");
  for (const file of [origin.compose.file, origin.dockerfile]) {
    assert.deepEqual(Object.keys(file).toSorted(), ["path", "repo"]);
  }
  assert.ok(!("rebuilt" in origin), "a project has the real Dockerfile");
});

test("api-containers-origin--rebuilt: a container with no file has rebuilt lines", () => {
  const { compose, dockerfile, rebuilt, networks } = fixture("api-containers-origin--rebuilt");
  assert.deepEqual([compose.file, dockerfile], [undefined, undefined]);
  for (const { text, lost } of rebuilt.lines) {
    assert.deepEqual([typeof text, typeof lost], ["string", "boolean"]);
  }
  assert.ok(networks.some((network) => network.neighbors.length > 0));
});

test("engine.container.reveal: each value that the detail marks is a text", () => {
  const { status, values } = fixture("engine.container.reveal");
  assert.equal(status, "ok");
  for (const { name, value } of values.environment) assert.equal(typeof value, "string", name);
  for (const { key, value } of values.labels) assert.equal(typeof value, "string", key);
  for (const { source } of values.mounts) assert.equal(typeof source, "string");
});

test("containers-log: a line has its stream and its text, and a time when it was asked", () => {
  const [timed, plain] = fixture("containers-log").lines;
  assert.equal(timed.stream, "stdout");
  assert.ok(!Number.isNaN(Date.parse(timed.at)), timed.at);
  assert.deepEqual(Object.keys(plain).toSorted(), ["stream", "text"]);
  assert.deepEqual(fixture("containers-log-end"), { reason: "ended" });
});

test("machine-meter: the frame holds the live entry of this daemon with its numbers", () => {
  const { daemons } = fixture("machine-meter");
  assert.equal(daemons.length, 1);
  const [entry] = daemons;
  assert.equal(entry.daemon, "local");
  assert.equal(entry.state, "live");
  assert.equal(typeof entry.cpu, "number");
  assert.equal(typeof entry.memory.used, "number");
  assert.equal(typeof entry.memory.total, "number");
});

test("machine-meter, fleet: every state word is there, numbers only on a live entry", () => {
  const { daemons } = fixture("machine-meter--fleet");
  for (const state of ["live", "disconnected", "unsupported"]) {
    assert.ok(daemons.some((e) => e.state === state), `an entry is ${state}`);
  }
  for (const entry of daemons) {
    if (entry.state === "live") {
      assert.equal(typeof entry.cpu, "number", entry.daemon);
      assert.equal(typeof entry.memory.used, "number", entry.daemon);
    } else {
      assert.equal(entry.cpu, null, entry.daemon);
      assert.equal(entry.memory, null, entry.daemon);
    }
  }
});

test("machine-detail: a performance frame has its numbers, devices and history", () => {
  const frame = fixture("machine-detail");
  assert.equal(frame.view, "performance");
  assert.equal(frame.state, "live");
  assert.equal(typeof frame.cpu, "number");
  assert.ok(frame.disks.length > 0 && frame.network.length > 0);
  for (const disk of frame.disks) {
    if (disk.busy === null) assert.equal(typeof disk.unknown.busy, "string", disk.name);
  }
  assert.equal(frame.history.hour.at.length, frame.history.hour.cpu.length);
  assert.equal(frame.history.day.at.length, frame.history.day.cpu_peak.length);
});

test("machine-detail--top: each row has its pid, and each null its reason", () => {
  const frame = fixture("machine-detail--top");
  assert.equal(frame.view, "top");
  assert.equal(frame.sort, "cpu");
  assert.ok(frame.rows.length > 0 && frame.rows.length <= 10);
  for (const row of frame.rows) {
    assert.equal(typeof row.pid, "number");
    assert.equal(typeof row.belongs.kind, "string");
    for (const key of ["name", "path", "owner", "cpu", "memory", "io"]) {
      if (row[key] === null) assert.equal(typeof row.unknown[key], "string", `${row.pid} ${key}`);
    }
  }
});

test("machine-detail--ports: each row has its port, reach and owner, and each null its reason", () => {
  const frame = fixture("machine-detail--ports");
  assert.equal(frame.view, "ports");
  assert.ok(frame.rows.length > 0);
  for (const row of frame.rows) {
    assert.equal(typeof row.port, "number");
    assert.ok(["this_machine", "network"].includes(row.reach), `${row.port}`);
    assert.equal(typeof row.belongs_to.kind, "string");
    assert.ok(["tcp", "udp"].includes(row.protocol), `${row.port}`);
    assert.equal(typeof row.system, "boolean");
    assert.equal(row.addresses[0], row.address);
    for (const key of ["pid", "process", "connections", "cpu", "memory", "io", "path", "owner", "started"]) {
      if (row[key] === null) assert.equal(typeof row.unknown[key], "string", `${row.port} ${key}`);
    }
  }
});

test("consoles.survey and its status: the reply says if the survey is on and where", () => {
  for (const reply of [fixture("consoles.survey"), fixture("consoles.survey.status")]) {
    assert.equal(reply.status, "ok");
    assert.equal(typeof reply.on, "boolean");
    assert.equal(typeof reply.dir, "string");
  }
});

test("api-attention machine requests: each kind keeps its id and cannot be dismissed", () => {
  const cases = [
    [fixture("api-attention--memory-short"), "memory-short", /^machine-memory$/u],
    [fixture("api-attention--disk-nearly-full"), "disk-nearly-full", /^machine-disk:.+$/u],
  ];
  for (const [reply, kind, id] of cases) {
    const [request] = reply.requests;
    assert.equal(request.kind, kind);
    assert.match(request.id, id);
    assert.equal(request.dismissable, false, kind);
  }
});
