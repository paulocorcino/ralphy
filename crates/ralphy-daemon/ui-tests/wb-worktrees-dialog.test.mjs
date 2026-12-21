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
import { exactTime } from "../assets/ui/wb-time.ts";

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
  shell.$store.modals.toast = () => {};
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

const rowOf = (dialog, path) => dialog.allRows().find((r) => r.path === path);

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

test("the project menu removes the project from Ralphy, after its confirm", async () => {
  const { dialog, asked } = page({ answer: false });
  globalThis.window.dispatchEvent(new CustomEvent("workbench:project-menu", { detail: { project: P, anchor: button() } }));
  await tick();
  const html = partMarkup("wb-worktrees-dialog.part.html");
  assert.match(html, /class="menu-item danger"[^>]*@click="removeFromMenu\(\)"/u);
  assert.doesNotMatch(partMarkup("wb-project-row.part.html"), /removeProject/u);
  dialog.removeFromMenu();
  await tick();
  assert.equal(dialog.menu.open, false);
  assert.deepEqual(asked.map((o) => o.title), ["Remove project"]);
});

test("each row shows its name, where it is, and a badge for its state", async () => {
  const { dialog } = await opened();
  dialog.setTab("all");
  assert.deepEqual(
    // The age of the last commit ends `where`; it depends on today.
    dialog.rows().map(({ name, where, badge, badgeClass }) => ({
      name,
      where: where.replace(/ · \d+[mhd] ago$/u, ""),
      badge,
      badgeClass,
    })),
    [
      { name: "/work/repo", where: "Main checkout · main", badge: "Main", badgeClass: "badge tone-info" },
      {
        name: "a",
        where: ".claude/worktrees · Console 7 · claude · agent-a",
        badge: "Finished",
        badgeClass: "badge tone-gold",
      },
      {
        name: "b",
        where: ".codex/worktrees · Run 20261210-1 · codex · agent-b",
        badge: "Finished",
        badgeClass: "badge tone-gold",
      },
      {
        name: "c",
        where: ".claude/worktrees · Console 8 · claude · agent-c",
        badge: "Changes",
        badgeClass: "badge tone-warn",
      },
    ],
  );
  const html = partMarkup("wb-worktrees-dialog.part.html");
  for (const field of ["name", "badge"]) {
    assert.match(html, new RegExp(`x-text="row\\.${field}"`, "u"), field);
  }
  assert.match(html, /x-text="whereText\(row\)"/u);
});

test("the tabs show the trees Ralphy made, the others, or all", async () => {
  const { dialog } = await opened({
    reply: listingWith((t) =>
      t.path === PENDING.path ? { ...t, kind: "operator", origins: [], state: "not-agent" } : t,
    ),
  });
  const paths = () => dialog.rows().map((r) => r.path);
  assert.equal(dialog.wt.tab, "ralphy", "the modal opens on the trees Ralphy made");
  assert.deepEqual(paths(), [FINISHED.path, REPLY.checkouts.trees[2].path]);
  assert.deepEqual(
    ["ralphy", "other", "all"].map((t) => dialog.tabLabel(t)),
    ["Ralphy (2)", "Other (2)", "All"],
  );
  dialog.setTab("other");
  assert.deepEqual(paths(), ["/work/repo", PENDING.path]);
  assert.equal(dialog.otherNoteShown(), true);
  assert.equal(dialog.cleanShown(), false, "Other holds nothing Ralphy removes");
  dialog.setTab("all");
  assert.equal(paths().length, 4);
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /:class="\{ on: tabOn\('other'\) \}" @click="setTab\('other'\)" x-text="tabLabel\('other'\)"/u,
  );
});

test("with no agent worktree the Ralphy tab says why and hides remove finished", async () => {
  const { dialog } = await opened({
    reply: listingWith((t) =>
      t.kind === "primary" ? t : { ...t, kind: "operator", origins: [], state: "not-agent" },
    ),
  });
  assert.deepEqual(dialog.rows(), []);
  assert.match(dialog.emptyText(), /^No agent worktrees\. Ralphy lists one here when an agent/u);
  assert.equal(dialog.cleanShown(), false);
  dialog.setTab("other");
  assert.equal(dialog.emptyText(), "", "CONTROL: the Other tab has rows");
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /x-show="cleanShown\(\)" @click="cleanFinished\(\)"/u,
  );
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

const operator = (t) => ({ ...t, kind: "operator", origins: [], state: "not-agent" });

test("remove on a tree of the operator always asks, and discards only after a yes", async () => {
  // A clean tree: the confirm says Ralphy did not make it; no `discard`.
  const clean = await opened({
    reply: listingWith((t) => (t.path === PENDING.path ? operator(t) : t)),
  });
  const row = rowOf(clean.dialog, PENDING.path);
  assert.equal(row.kind, "Not made by an agent in Ralphy");
  assert.equal(row.removable, true);
  assert.equal(row.copyable, true);
  await clean.dialog.removeTree(row);
  assert.equal(clean.asked.length, 1, "it asks first");
  assert.match(clean.asked[0].message, /Ralphy did not make .*Its branch stays\./u);
  assert.deepEqual(clean.spawned.map((s) => s.payload), [{ repo: "o/r", path: PENDING.path }]);
  // A tree with changes: the confirm names the loss, and a yes sends `discard`.
  const dirty = await opened({
    reply: listingWith((t) =>
      t.path === PENDING.path ? { ...operator(t), state: "pending-changes" } : t,
    ),
  });
  await dirty.dialog.removeTree(rowOf(dirty.dialog, PENDING.path));
  assert.match(dirty.asked[0].message, /uncommitted changes will be lost/u);
  assert.deepEqual(dirty.spawned.map((s) => s.payload), [
    { repo: "o/r", path: PENDING.path, discard: true },
  ]);
  // No: nothing is sent.
  const no = await opened({
    answer: false,
    reply: listingWith((t) => (t.path === PENDING.path ? operator(t) : t)),
  });
  await no.dialog.removeTree(rowOf(no.dialog, PENDING.path));
  assert.deepEqual(no.spawned, []);
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /<template x-if="row\.copyable">\s*<button class="head-act worktrees-copy"/u,
  );
});

test("trees of the operator are picked, all at once, and removed after a confirm", async () => {
  const t = await opened({
    reply: listingWith((x) => (x.path === PENDING.path || x.path === FINISHED.path ? operator(x) : x)),
  });
  t.dialog.setTab("other");
  assert.equal(t.dialog.pickColumn(), true);
  assert.equal(t.dialog.allPicked(), false);
  t.dialog.togglePickAll();
  assert.equal(t.dialog.allPicked(), true);
  assert.equal(t.dialog.removePickedLabel(), "Remove 2 selected");
  t.dialog.togglePick(rowOf(t.dialog, FINISHED.path));
  assert.equal(t.dialog.removePickedLabel(), "Remove 1 selected");

  await t.dialog.removePicked();

  assert.equal(t.asked.length, 1, "it asks first");
  assert.match(t.asked[0].message, /None of them has changes\./u);
  assert.deepEqual(t.spawned.map((s) => s.payload), [{ repo: "o/r", path: PENDING.path }]);
  assert.equal(t.dialog.removePickedShown(), false, "the ticks are cleared");
  t.dialog.setTab("ralphy");
  assert.equal(t.dialog.pickColumn(), false, "CONTROL: Ralphy's trees have no checkbox");
});

test("remove selected counts the trees that lose work and discards them", async () => {
  const t = await opened({
    reply: listingWith((x) => {
      if (x.path === PENDING.path) return { ...operator(x), state: "unique-commits" };
      return x.path === FINISHED.path ? operator(x) : x;
    }),
  });
  t.dialog.setTab("other");
  t.dialog.togglePickAll();

  await t.dialog.removePicked();

  assert.match(t.asked[0].message, /Remove 2 worktree\(s\)\? 1 of them have .* will be lost\./u);
  assert.deepEqual(t.spawned.map((s) => s.payload), [
    { repo: "o/r", path: FINISHED.path },
    { repo: "o/r", path: PENDING.path, discard: true },
  ]);
});

const consoleOrigin = (n) => ({ origin: `console:${n}`, vendor: "claude", created: "", branch_created: false });

test("a row with many origins shows three, and Show more shows the rest", async () => {
  const { dialog } = await opened({
    reply: listingWith((t) =>
      t.path === FINISHED.path ? { ...t, origins: [1, 2, 3, 4, 5].map((n) => consoleOrigin(n)) } : t,
    ),
  });
  const row = rowOf(dialog, FINISHED.path);
  const three = "Console 1 · claude, Console 2 · claude, Console 3 · claude";
  assert.equal(row.more, 2);
  assert.match(dialog.whereText(row), new RegExp(`· ${three}, and 2 more · agent-a · `, "u"));
  assert.equal(dialog.moreLabel(row), "Show more");
  dialog.toggleMore(row);
  assert.match(dialog.whereText(row), /, Console 5 · claude · agent-a · /u);
  assert.equal(dialog.moreLabel(row), "Show less");
  dialog.toggleMore(row);
  assert.match(dialog.whereText(row), /and 2 more/u);
  const few = rowOf(dialog, PENDING.path);
  assert.equal(few.more, 0, "CONTROL: one origin has no Show more");
  assert.equal(dialog.whereText(few), few.whereAll);
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /class="worktrees-more" type="button" x-show="row\.more" @click="toggleMore\(row\)" x-text="moreLabel\(row\)"/u,
  );
});

test("a row shows the folder, branch or commit, age, last subject, and a tree outside", async () => {
  const { dialog } = await opened({
    reply: listingWith((t) =>
      t.path === PENDING.path ? { ...operator(t), branch: "", outside_root: true } : t,
    ),
  });
  const detached = rowOf(dialog, PENDING.path);
  assert.match(detached.where, /^\.claude\/worktrees · d4e5f6a · \d+d ago$/u);
  assert.equal(detached.head, "Start the report");
  assert.equal(detached.headTitle, `Last commit d4e5f6a, ${exactTime("2026-12-10T10:00:00Z")}`);
  assert.equal(detached.outside, true);
  const far = await opened({
    reply: listingWith((t) => (t.path === PENDING.path ? { ...t, path: "/home/u/tmp/spb/r2" } : t)),
  });
  assert.match(rowOf(far.dialog, "/home/u/tmp/spb/r2").where, /^…\/tmp\/spb · /u);
  const onBranch = rowOf(dialog, FINISHED.path);
  assert.match(onBranch.where, / · agent-a · \d+d ago$/u, "CONTROL: a branch is named");
  assert.equal(onBranch.outside, false);
  assert.match(
    partMarkup("wb-worktrees-dialog.part.html"),
    /<span class="badge tone-info worktrees-outside" x-show="row\.outside"[^>]*>Outside</u,
  );
});

test("select folder ticks every tree of the operator in that folder", async () => {
  const PICKED = REPLY.checkouts.trees[2];
  const t = await opened({
    reply: listingWith((x) => (x.path === REPLY.checkouts.trees[0].path ? x : operator(x))),
  });
  t.dialog.setTab("other");
  assert.equal(t.dialog.pickFoldersShown(), true);
  assert.deepEqual(
    t.dialog.pickFolders().map((f) => f.label),
    ["/work/repo/.claude/worktrees (2)", "/work/repo/.codex/worktrees (1)"],
  );

  t.dialog.folderPick = "/work/repo/.claude/worktrees";
  t.dialog.pickFolder();

  assert.deepEqual(t.dialog.picked.toSorted(), [FINISHED.path, PENDING.path].toSorted());
  assert.equal(t.dialog.isPicked(rowOf(t.dialog, PICKED.path)), false);
  assert.equal(t.dialog.folderPick, "", "the list shows its prompt again");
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
    /:disabled="rowRemoveOff\(row\)" :title="row\.removeTitle"/u,
  );
});

test("clean finished removes every finished tree", async () => {
  const { dialog, spawned, asked } = await opened();
  assert.equal(dialog.cleanLabel(), "Remove 2 finished");
  assert.equal(dialog.cleanShown(), true);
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
  dialog.setTab("all");
  assert.deepEqual(
    dialog.rows().map(({ path, kind, removable }) => ({ path, kind, removable })),
    [
      { path: "/work/repo", kind: "Primary", removable: false },
      { path: "/work/repo/.ralphy/worktrees/wt-a", kind: "Worktree", removable: false },
    ],
  );
  assert.equal(dialog.listNote(), "Could not list every working tree. Showing the worktrees of the project only.");
  assert.equal(dialog.cleanShown(), false);
});
