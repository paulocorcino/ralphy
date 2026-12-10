// Unit tests for assets/ui/wb-worktrees-dialog.ts: the project row's `⋯`
// menu and the Worktrees modal, the component `wbWorktreesDialog`. It is
// built with `loadComponent`, so a test here also fails when it reads a
// shell() name it does not list in `uses`. The rows come from the
// shared reply `worktree.list` (the CLI's `trees`), and a removal answers with
// the shared reply `worktree.gc`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

const tick = () => new Promise((r) => { setTimeout(r, 0); });

// The fixture's trees, by name: the primary, two finished Agent worktrees and
// one with uncommitted changes.
const REPLY = fixture("worktree.list");
const [, FINISHED, , PENDING] = REPLY.checkouts.trees;

// The listing with each tree passed through `change`.
function listingWith(change) {
  return { ...REPLY, checkouts: { ...REPLY.checkouts, trees: REPLY.checkouts.trees.map(change) } };
}

// One page with the component. `worktree.list` answers
// `reply`; each `worktree.gc` is recorded in `spawned` and answers as the
// daemon does: the `spawned` ack, the shared reply, then `exited`. `answer` is what the confirm dialog says; each question asked
// is in `asked`.
function page({ reply = REPLY, answer = true } = {}) {
  const loaded = loadShell({ window: fakeWindow() });
  const dialog = loadComponent("wbWorktreesDialog", { from: loaded }).scope;
  const shell = loaded.state;
  const spawned = [];
  const asked = [];
  globalThis.window.WBDaemon.observe = (verb) =>
    Promise.resolve(verb === "worktree.list" ? reply : { status: "error", message: "no" });
  globalThis.window.WBDaemon.spawn = (verb, payload, onStatus) => {
    spawned.push({ verb, payload });
    onStatus({ status: "spawned", pid: 1 });
    onStatus(fixture("worktree.gc"));
    onStatus({ status: "exited", code: 0 });
    return spawned.length;
  };
  shell.$store.modals.askConfirm = (opts) => (asked.push(opts), Promise.resolve(answer));
  dialog.init();
  return { shell, dialog, spawned, asked };
}

const P = { slug: "o/r", name: "o/r", path: "/work/repo" };

async function opened(opts) {
  const t = page(opts);
  t.dialog.openWorktrees({ ref: "o/r", name: "o/r" });
  await tick();
  return t;
}

const rowOf = (dialog, path) => dialog.rows().find((r) => r.path === path);

test("wbWorktreesDialog lists only shell() names in uses", () => {
  const { data, shell } = loadComponent("wbWorktreesDialog");
  for (const n of data.uses) assert.ok(n in shell, n);
});

// The `⋯` button of a row: where the menu hangs, and what it says it opened.
function button() {
  const attrs = {};
  return {
    attrs,
    getBoundingClientRect: () => ({ bottom: 40, right: 300 }),
    setAttribute: (k, v) => (attrs[k] = v),
  };
}

test("the project menu shows Worktrees with the finished count", async () => {
  const { dialog, shell } = page();
  const at = button();
  globalThis.window.dispatchEvent(new CustomEvent("workbench:project-menu", { detail: { project: P, anchor: at } }));
  await tick();
  assert.equal(dialog.menu.open, true);
  assert.equal(at.attrs["aria-expanded"], "true");
  assert.ok(shell.$store.checkouts.listingOf("o/r"), "opening the menu reads the listing");
  assert.equal(dialog.menuFinished(), 2);
  assert.equal(dialog.menuFinishedShown(), true);
  // The row's button asks for the menu; the item is the word and the badge,
  // bound to the count.
  const row = partMarkup("wb-project-row.part.html");
  assert.match(row, /<svg x-icon="'ellipsis'">/u);
  assert.match(row, /@click\.stop="\$dispatch\('workbench:project-menu', \{ project: p, anchor: \$el \}\)"/u);
  const html = partMarkup("wb-worktrees-dialog.part.html");
  assert.match(html, /<span>Worktrees<\/span>/u);
  assert.match(html, /class="chg-badge finished-count" x-show="menuFinishedShown\(\)" x-text="menuFinished\(\)"/u);
  // The item opens the modal on that project.
  dialog.openFromMenu();
  assert.equal(dialog.menu.open, false);
  assert.equal(at.attrs["aria-expanded"], "false");
  assert.deepEqual([dialog.wt.open, dialog.wt.ref], [true, "o/r"]);
});

test("the worktrees list shows path kind origin and state for each tree", async () => {
  const { dialog } = await opened();
  assert.equal(dialog.wt.open, true);
  assert.deepEqual(
    dialog.rows().map(({ path, kind, origin, state }) => ({ path, kind, origin, state })),
    [
      { path: "/work/repo", kind: "Primary", origin: "—", state: "—" },
      {
        path: "/work/repo/.claude/worktrees/a",
        kind: "Agent worktree",
        origin: "Console 7 (claude)",
        state: "Finished",
      },
      {
        path: "/work/repo/.codex/worktrees/b",
        kind: "Agent worktree",
        origin: "Run 20261210-1 (codex)",
        state: "Finished",
      },
      {
        path: "/work/repo/.claude/worktrees/c",
        kind: "Agent worktree",
        origin: "Console 8 (claude)",
        state: "Uncommitted changes",
      },
    ],
  );
  const html = partMarkup("wb-worktrees-dialog.part.html");
  for (const field of ["path", "kind", "origin", "state"]) {
    assert.match(html, new RegExp(`x-text="row\\.${field}"`, "u"), field);
  }
});

test("remove on a finished tree runs at once", async () => {
  const { dialog, spawned, asked } = await opened();
  await dialog.removeTree(rowOf(dialog, FINISHED.path));
  assert.deepEqual(asked, []);
  assert.deepEqual(spawned, [{ verb: "worktree.gc", payload: { repo: "o/r", path: FINISHED.path } }]);
});

test("remove on a tree with changes asks first and names what would be lost", async () => {
  // No: nothing is sent.
  const no = await opened({ answer: false });
  await no.dialog.removeTree(rowOf(no.dialog, PENDING.path));
  assert.equal(no.asked.length, 1);
  assert.match(no.asked[0].message, new RegExp(PENDING.path.replaceAll(".", "\\."), "u"));
  assert.match(no.asked[0].message, /uncommitted changes will be lost/u);
  assert.deepEqual(no.spawned, []);
  // Yes: the removal is sent with `discard`.
  const yes = await opened();
  await yes.dialog.removeTree(rowOf(yes.dialog, PENDING.path));
  assert.deepEqual(yes.spawned, [
    { verb: "worktree.gc", payload: { repo: "o/r", path: PENDING.path, discard: true } },
  ]);
  // Commits no branch holds are named as such.
  const commits = await opened({
    reply: listingWith((t) => (t.path === PENDING.path ? { ...t, state: "unique-commits" } : t)),
  });
  await commits.dialog.removeTree(rowOf(commits.dialog, PENDING.path));
  assert.match(commits.asked[0].message, /commits that no branch holds will be lost/u);
  assert.match(commits.asked[0].message, new RegExp(PENDING.path.replaceAll(".", "\\."), "u"));
});

test("a tree of the operator has no remove", async () => {
  const { dialog } = await opened({
    reply: listingWith((t) =>
      t.path === PENDING.path ? { ...t, kind: "operator", origins: [], state: "not-agent" } : t,
    ),
  });
  const row = rowOf(dialog, PENDING.path);
  assert.equal(row.kind, "Yours");
  assert.equal(row.removable, false);
  assert.equal(rowOf(dialog, FINISHED.path).removable, true, "CONTROL: an Agent worktree has one");
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /<template x-if="row\.removable">\s*<button class="btn worktrees-remove"/u,
  );
});

test("remove is off for a tree whose origin is live, with the reason", async () => {
  const { dialog, spawned } = await opened({
    reply: listingWith((t) => (t.path === PENDING.path ? { ...t, state: "origin-live" } : t)),
  });
  const row = rowOf(dialog, PENDING.path);
  assert.equal(row.removable, true);
  assert.equal(row.removeOff, true);
  assert.equal(row.removeTitle, "The console or run that made this worktree is still working.");
  assert.equal(rowOf(dialog, FINISHED.path).removeOff, false, "CONTROL: a finished tree is on");
  await dialog.removeTree(row);
  assert.deepEqual(spawned, [], "a turned-off button sends nothing");
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /:disabled="row\.removeOff" :title="row\.removeTitle"/u,
  );
});

test("clean finished removes every finished tree", async () => {
  const { dialog, spawned, asked } = await opened();
  assert.equal(dialog.cleanLabel(), "Clean finished (2)");
  await dialog.cleanFinished();
  assert.deepEqual(asked, []);
  assert.deepEqual(spawned, [{ verb: "worktree.gc", payload: { repo: "o/r" } }]);
  // The reply's kept tree is said with its reason.
  assert.equal(dialog.wt.note, "Kept /work/repo/.claude/worktrees/a: Uncommitted changes");
});

test("a run that ends with only an error frame leaves the modal not busy", async () => {
  const { dialog } = await opened();
  globalThis.window.WBDaemon.spawn = (verb, payload, onStatus) => {
    onStatus({ status: "error", message: "The connection closed early." });
    return 1;
  };
  await dialog.cleanFinished();
  assert.equal(dialog.wt.busy, false);
  assert.match(dialog.wt.error, /did not start the command|closed early/u);
});

test("the setting allow agent worktrees outside the project is in the repo settings", () => {
  const section = WB_SETTINGS.find((s) => s.items.some((it) => it.key === "worktree.allow_outside"));
  assert.ok(section, "no section offers worktree.allow_outside");
  assert.equal(section.scope, "project");
  const item = section.items.find((it) => it.key === "worktree.allow_outside");
  assert.equal(item.type, "toggle");
  assert.equal(item.label, "Allow agent worktrees outside the project");
});

test("a listing with no trees shows the old list of worktrees", async () => {
  const old = { status: "ok", checkouts: { primary: "/work/repo", worktrees: [{ name: "wt-a", path: "/work/repo/.ralphy/worktrees/wt-a", branch: "wt-a", base: "main", dirty: false }] } };
  const { dialog } = await opened({ reply: old });
  assert.deepEqual(
    dialog.rows().map(({ path, kind, removable }) => ({ path, kind, removable })),
    [
      { path: "/work/repo", kind: "Primary", removable: false },
      { path: "/work/repo/.ralphy/worktrees/wt-a", kind: "Worktree", removable: false },
    ],
  );
  assert.equal(dialog.listNote(), "Could not list every working tree. Showing the worktrees of the project only.");
  assert.equal(dialog.cleanLabel(), "Clean finished (0)");
});
