// Unit tests for the removal of ticked worktrees in the Worktrees modal
// (`wb-worktrees-dialog.ts` with `wb-worktrees-removal.ts`): the run goes on
// while the modal is closed, shows its progress when the modal opens again,
// and ends with a toast. Each `worktree.gc` here waits until the test ends it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell } from "./harness.mjs";

const tick = () => new Promise((r) => { setTimeout(r, 0); });

const REPLY = fixture("worktree.list");
const operator = (t) => ({ ...t, kind: "operator", origins: [], state: "not-agent" });
// Two trees of the operator, with no changes: the Other tab lists them.
const OTHER = {
  ...REPLY,
  checkouts: { ...REPLY.checkouts, trees: REPLY.checkouts.trees.map((t, i) => (i > 0 ? operator(t) : t)) },
};
const removedLine = (path) =>
  `${JSON.stringify({ removed: [path], pruned: [], kept: [], refused: [], branches_kept: [] })}\n`;

// A page whose `worktree.gc` calls wait in `held` until `end(i, code)`.
async function page() {
  const loaded = loadShell({ window: fakeWindow() });
  const dialog = loadComponent("wbWorktreesDialog", { from: loaded }).scope;
  const shell = loaded.state;
  const held = [];
  const toasts = [];
  globalThis.window.WBDaemon.observe = (verb) =>
    Promise.resolve(verb === "worktree.list" ? OTHER : { status: "error", message: "no" });
  globalThis.window.WBDaemon.spawn = (verb, payload, onStatus) => {
    held.push({ payload, onStatus });
    onStatus({ status: "spawned", pid: 1 });
    return held.length;
  };
  shell.$store.modals.askConfirm = () => Promise.resolve(true);
  shell.$store.modals.toast = (text) => toasts.push(text);
  dialog.init();
  dialog.openWorktrees({ ref: "o/r", name: "o/r" });
  await tick();
  dialog.setTab("other");
  dialog.togglePickAll();
  const end = async (i, code = 0) => {
    const { payload, onStatus } = held[i];
    if (code === 0) onStatus({ status: "output", chunk: removedLine(payload.path) });
    onStatus({ status: "exited", code });
    await tick();
    await tick();
  };
  return { dialog, held, toasts, end };
}

const nameOf = (path) => path.split("/").at(-1);

test("a removal shows its progress again when the modal opens again", async () => {
  const { dialog, held, end } = await page();
  const paths = dialog.pickedShown().map((r) => r.path);
  assert.ok(paths.length >= 2, "the fixture has at least two trees of the operator");
  const running = dialog.removePicked();
  await tick();

  dialog.closeWorktrees();
  dialog.openWorktrees({ ref: "o/r", name: "o/r" });
  dialog.setTab("other");

  assert.equal(dialog.progressShown(), true);
  assert.equal(dialog.progressText(), `Removing 1 of ${paths.length}: ${nameOf(paths[0])}…`);
  assert.equal(dialog.removeBlocked(), true, "no second removal while one runs");
  const second = dialog.allRows().find((r) => r.path === paths[1]);
  assert.equal(dialog.rowClass(second)["is-queued"], true);
  assert.equal(dialog.rowRemoveOff(second), true);

  for (let i = 0; i < paths.length; i += 1) {
    while (held.length <= i) await tick();
    await end(i);
  }
  await running;
  assert.equal(dialog.progressShown(), false, "the line goes at the end");
  assert.equal(dialog.removeBlocked(), false);
});

test("a removal keeps its project when the modal opens another one", async () => {
  const { dialog, held, end } = await page();
  const count = dialog.pickedShown().length;
  const running = dialog.removePicked();
  await tick();

  dialog.openWorktrees({ ref: "other/project", name: "other/project" });
  assert.equal(dialog.progressShown(), false, "the other project has no removal");
  for (let i = 0; i < count; i += 1) {
    while (held.length <= i) await tick();
    await end(i);
  }
  await running;

  assert.deepEqual(
    held.map((h) => h.payload.repo),
    held.map(() => "o/r"),
  );
});

test("the end of a removal says how many trees went in a toast", async () => {
  const ok = await page();
  const count = ok.dialog.pickedShown().length;
  const done = ok.dialog.removePicked();
  for (let i = 0; i < count; i += 1) {
    while (ok.held.length <= i) await tick();
    await ok.end(i);
  }
  await done;
  assert.deepEqual(ok.toasts, [`Removed ${count} worktrees.`]);

  const bad = await page();
  const failing = bad.dialog.removePicked();
  for (let i = 0; i < count; i += 1) {
    while (bad.held.length <= i) await tick();
    await bad.end(i, i === 0 ? 1 : 0);
  }
  await failing;
  assert.deepEqual(bad.toasts, [`Removed ${count - 1} of ${count} worktrees. 1 was not removed.`]);
  assert.match(bad.dialog.wt.note, /ended with code 1/u, "the modal names the failure");
});
