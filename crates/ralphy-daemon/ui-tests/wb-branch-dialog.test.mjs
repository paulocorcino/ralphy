// Unit tests for assets/ui/wb-branch-dialog.ts, the Alpine component of the
// Switch branch modal and the checkout menu. The component is built with
// `loadComponent`, so every test here also fails when it reads a shell() name
// it does not list in `uses`, or assigns a shell() field (ADR-0073 D4).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, loadComponent, loadShell } from "./harness.mjs";

// ---- the component and its markup ---------------------------------------------

test("wbBranchDialog lists only shell() names in uses, and its members left shell()", () => {
  const { data, shell } = loadComponent("wbBranchDialog");
  for (const n of data.uses) assert.ok(n in shell, n);
  for (const n of Object.keys(data)) {
    if (n !== "uses" && n !== "init") assert.ok(!(n in shell), `shell() still has ${n}`);
  }
});

// ---- the workbench events ------------------------------------------------------

// One page with the shell, the files, the Changes view and the branch dialog,
// and a window that delivers the events it is sent, as the browser does.
function page() {
  const loaded = loadShell({ window: fakeWindow() });
  const dialog = loadComponent("wbBranchDialog", { from: loaded }).scope;
  const files = loadComponent("wbFiles", { from: loaded }).scope;
  const changes = loadComponent("wbChanges", { from: loaded }).scope;
  dialog.init();
  return { shell: loaded.state, dialog, files, changes };
}

test("the branch chip and the two checkout chips reach the branch dialog through events", () => {
  const { shell, dialog, files, changes } = page();
  const calls = [];
  dialog.openBranchModal = (p) => calls.push(["branch", p.slug]);
  dialog.openCheckoutChip = (p, anchor) => calls.push(["menu", p.slug, anchor]);
  const p = { slug: "o/r" };
  let stopped = 0;
  const click = { stopPropagation: () => stopped++ };
  // CONTROL: a collapsed row's chip is only the change count, and its click
  // falls through to the row.
  shell.branchChipClick(p, click);
  assert.deepEqual(calls, []);
  shell.$store.projects.setOpen("o/r");
  shell.branchChipClick(p, click);
  assert.equal(stopped, 1);
  files.checkoutChipClick(p, "files-anchor");
  changes.checkoutChipClick(p, "changes-anchor");
  assert.deepEqual(calls, [
    ["branch", "o/r"],
    ["menu", "o/r", "files-anchor"],
    ["menu", "o/r", "changes-anchor"],
  ]);
});

// ---- a branch another worktree holds (#622) ------------------------------------

// A picker open on `o/r` whose `branch.list` answers with `worktrees`; every
// verb the dialog sends is recorded in `verbs`.
async function heldPicker(replies = {}) {
  const { dialog } = page();
  const verbs = [];
  globalThis.WBDaemon = globalThis.window.WBDaemon; // `_mutateBranch` reads the bare global
  globalThis.window.WBDaemon.observe = (verb, args) => {
    verbs.push([verb, args.name ?? null]);
    return Promise.resolve(replies[verb] ?? null);
  };
  dialog.branchModal = {
    slug: "o/r",
    filter: "",
    branches: [],
    current: "main",
    primaryBranch: "main",
    dirty: false,
    checkoutDirty: false,
    worktrees: {},
  };
  replies["branch.list"] = {
    status: "ok",
    branches: {
      current: "main",
      branches: ["main", "feat-a", "free"],
      worktrees: { main: "/repo", "feat-a": "/repo/wt-a" },
    },
  };
  await dialog.loadBranches("o/r");
  verbs.length = 0;
  return { dialog, verbs };
}

test("a branch held by another worktree is named by its path, never the current one", async () => {
  const { dialog } = await heldPicker();
  assert.equal(dialog.branchHeldBy("feat-a"), "/repo/wt-a");
  assert.equal(dialog.branchHeldBy("free"), "");
  // CONTROL: `main` is in the map, but this tree has it.
  assert.equal(dialog.branchHeldBy("main"), "");
});

test("a row shows the check mark for the current branch and is disabled when held", async () => {
  const { dialog } = await heldPicker();
  assert.equal(dialog.branchIsCurrent("main"), true);
  assert.equal(dialog.branchIsCurrent("free"), false);
  assert.equal(dialog.branchIcon("main"), "bi-check2");
  assert.equal(dialog.branchIcon("free"), "bi-git");
  assert.equal(dialog.branchAriaDisabled("feat-a"), "true");
  assert.equal(dialog.branchAriaDisabled("free"), null);
});

test("a held branch is still listed, and switching to it sends nothing", async () => {
  const { dialog, verbs } = await heldPicker();
  assert.deepEqual(dialog.branchList(), ["main", "feat-a", "free"]);
  dialog.branchModal.filter = "feat";
  assert.deepEqual(dialog.branchList(), ["feat-a"]);
  dialog.switchBranch("feat-a");
  dialog.branchEnter();
  assert.deepEqual(verbs, []);
  // CONTROL: a free branch is sent.
  dialog.switchBranch("free");
  assert.deepEqual(verbs, [["branch.switch", "free"]]);
});

// ---- the order of the list (#1495) ---------------------------------------------

const DAY = 86400000;
const isoAgo = (ms) => new Date(Date.now() - ms).toISOString();

// A picker whose `branch.list` names the default branch, the dates and the
// merged set, with its names newest commit first.
async function orderedPicker() {
  const { dialog } = page();
  globalThis.window.WBDaemon.observe = () =>
    Promise.resolve({
      status: "ok",
      branches: {
        current: "dev",
        branches: ["feat-new", "old-a", "main", "dev", "feat-alpha", "old-b"],
        default: "main",
        dates: { "feat-new": isoAgo(3 * DAY), main: isoAgo(5 * DAY), dev: isoAgo(6 * DAY) },
        merged: ["old-a", "old-b"],
      },
    });
  dialog.branchModal = {
    slug: "o/r",
    filter: "",
    branches: [],
    current: "dev",
    primaryBranch: "dev",
    dirty: false,
    checkoutDirty: false,
    worktrees: {},
  };
  await dialog.loadBranches("o/r");
  return { dialog };
}

test("the current and the default branch come first, then the others newest first", async () => {
  const { dialog } = await orderedPicker();
  assert.deepEqual(dialog.branchList(), ["dev", "main", "feat-new", "feat-alpha"]);
  assert.equal(dialog.branchIsDefault("main"), true);
  assert.equal(dialog.branchAge("feat-new"), "3d");
  assert.equal(dialog.branchAge("old-b"), "", "no date, no age");
});

test("the merged branches wait in a closed group that a click or a search opens", async () => {
  const { dialog } = await orderedPicker();
  assert.deepEqual(dialog.mergedList(), [], "closed at first");
  assert.equal(dialog.mergedShown(), true);
  assert.equal(dialog.mergedLabel(), "Merged into main · 2");
  dialog.toggleMerged();
  assert.deepEqual(dialog.mergedList(), ["old-a", "old-b"]);
  dialog.toggleMerged();
  dialog.branchModal.filter = "old-b";
  assert.deepEqual(dialog.branchList(), []);
  assert.deepEqual(dialog.mergedList(), ["old-b"], "a search finds a merged branch");
  assert.equal(dialog.noBranchMatch(), false);
});

test("a peer on an older build keeps the old order: current first, then by name", async () => {
  const { dialog } = page();
  globalThis.window.WBDaemon.observe = () =>
    Promise.resolve({
      status: "ok",
      branches: { current: "main", branches: ["zeta", "main", "alpha"] },
    });
  dialog.branchModal = {
    slug: "o/r",
    filter: "",
    branches: [],
    current: "main",
    primaryBranch: "main",
    dirty: false,
    checkoutDirty: false,
    worktrees: {},
  };
  await dialog.loadBranches("o/r");
  assert.deepEqual(dialog.branchList(), ["main", "alpha", "zeta"]);
  assert.equal(dialog.mergedShown(), false);
});

test("a refused switch shows git's words after the act", async () => {
  const { dialog } = await heldPicker({
    "branch.switch": {
      status: "error",
      message:
        "Error: cannot switch branch: error: Your local changes to the following files would be overwritten by checkout",
    },
  });
  dialog.switchBranch("free");
  await new Promise((r) => {
    setTimeout(r, 0);
  });
  const note = dialog.$store.checkouts.branchError;
  assert.match(note, /^Could not switch branch: error: Your local changes/u);
});

const tick = () =>
  new Promise((r) => {
    setTimeout(r, 0);
  });

// ---- deleting a worktree --------------------------------------------------------

// A dialog on `o/r` with worktrees `wt-a` and `wt-b`. `worktree.remove` waits
// until the test calls `settle(name, reply)`; `worktree.list` answers `listed`.
function deleter() {
  const { shell, dialog } = page();
  const store = dialog.$store.checkouts;
  const pending = {};
  const sent = [];
  const notices = [];
  const flashed = [];
  let listed = ["wt-a", "wt-b"];
  const listing = () => ({
    primary: "/repo",
    worktrees: listed.map((name) => ({ name, branch: name })),
  });
  globalThis.window.WBDaemon.observe = (verb, args) => {
    sent.push([verb, args.name ?? null]);
    if (verb === "worktree.list") return Promise.resolve({ status: "ok", checkouts: listing() });
    return Promise.resolve(
      new Promise((resolve) => {
        pending[args.name] = resolve;
      }),
    );
  };
  globalThis.window.WBConsole.askNotice = (n) => notices.push(n.message);
  shell.$store.modals.askConfirm = () => Promise.resolve(true);
  shell.$store.modals.flash = (msg) => flashed.push(msg);
  const shown = () => (store.worktreeListings["o/r"]?.worktrees || []).map((w) => w.name);
  return {
    dialog,
    store,
    sent,
    notices,
    flashed,
    shown,
    tick,
    setListed: (names) => (listed = names),
    settle: async (name, reply) => (pending[name](reply), await tick(), await tick()),
  };
}

test("a deleted worktree leaves the list before the daemon answers, and another one can be deleted meanwhile", async () => {
  const d = deleter();
  await d.store.ensureWorktreeListing("o/r", true);
  assert.deepEqual(d.shown(), ["wt-a", "wt-b"]);
  const a = d.dialog.removeWorktree("o/r", { name: "wt-a" });
  await d.tick();
  assert.deepEqual(d.shown(), ["wt-b"]);
  const b = d.dialog.removeWorktree("o/r", { name: "wt-b" });
  await d.tick();
  assert.deepEqual(d.shown(), []);
  // CONTROL: the same worktree twice sends one delete.
  d.dialog.removeWorktree("o/r", { name: "wt-a" });
  await d.tick();
  assert.deepEqual(
    d.sent.filter(([v]) => v === "worktree.remove"),
    [
      ["worktree.remove", "wt-a"],
      ["worktree.remove", "wt-b"],
    ],
  );
  // wt-a is done first; the re-read must not bring back wt-b, still in flight.
  d.setListed(["wt-b"]);
  await d.settle("wt-a", { status: "ok" });
  assert.deepEqual(d.shown(), []);
  d.setListed([]);
  await d.settle("wt-b", { status: "ok" });
  await Promise.all([a, b]);
  assert.deepEqual(d.flashed, ["Worktree wt-a deleted", "Worktree wt-b deleted"]);
  assert.deepEqual(d.notices, []);
});

test("a refused delete brings the row back with a notice; a kept branch is a flash", async () => {
  const d = deleter();
  await d.store.ensureWorktreeListing("o/r", true);
  const a = d.dialog.removeWorktree("o/r", { name: "wt-a" });
  await d.tick();
  await d.settle("wt-a", {
    status: "error",
    message: "worktree 'wt-a' has uncommitted changes: commit or discard them first",
  });
  await a;
  assert.deepEqual(d.shown(), ["wt-a", "wt-b"]);
  assert.deepEqual(d.dialog.worktreeRemoving, {}, "a settled delete leaves no entry for its repo");
  assert.equal(d.notices.length, 1);
  assert.match(d.notices[0], /has uncommitted changes/u);
  d.setListed(["wt-a"]);
  const b = d.dialog.removeWorktree("o/r", { name: "wt-b" });
  await d.tick();
  await d.settle("wt-b", {
    status: "error",
    message: "removed worktree 'wt-b'; branch 'wt-b' kept: it has commits not on main",
  });
  await b;
  assert.equal(d.notices.length, 1, "a worktree that is gone opens no notice");
  assert.equal(d.flashed.length, 1);
  assert.match(d.flashed[0], /branch 'wt-b' kept: it has commits not on main/u);
});

test("a delete whose report throws can be tried again", async () => {
  const d = deleter();
  await d.store.ensureWorktreeListing("o/r", true);
  globalThis.window.WBConsole.askNotice = () => {
    throw new Error("the notice broke");
  };
  const a = assert.rejects(d.dialog.removeWorktree("o/r", { name: "wt-a" }), /the notice broke/u);
  await d.tick();
  await d.settle("wt-a", {
    status: "error",
    message: "worktree 'wt-a' has a live console: close it first",
  });
  await a;
  assert.deepEqual(d.dialog.worktreeRemoving, {});
  const b = d.dialog.removeWorktree("o/r", { name: "wt-a" });
  await d.tick();
  assert.deepEqual(
    d.sent.filter(([v]) => v === "worktree.remove"),
    [
      ["worktree.remove", "wt-a"],
      ["worktree.remove", "wt-a"],
    ],
  );
  d.setListed(["wt-b"]);
  await d.settle("wt-a", { status: "ok" });
  await b;
});

test("a delete that throws before it is sent does not hide the row", async () => {
  const d = deleter();
  await d.store.ensureWorktreeListing("o/r", true);
  let ingests = 0;
  globalThis.window.WBConsole.ingestWorktrees = () => {
    if (++ingests === 1) throw new Error("a title broke");
  };
  await assert.rejects(d.dialog.removeWorktree("o/r", { name: "wt-a" }), /a title broke/u);
  assert.deepEqual(
    d.sent.filter(([v]) => v === "worktree.remove"),
    [],
    "nothing was sent",
  );
  await d.store.ensureWorktreeListing("o/r", true);
  assert.deepEqual(d.shown(), ["wt-a", "wt-b"]);
});
