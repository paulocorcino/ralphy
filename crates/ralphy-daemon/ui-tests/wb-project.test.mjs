// Unit tests for assets/ui/wb-project.ts — how a project reads in the sidebar.
//
// These came over from app.test.mjs with the folds they exercise (ADR-0057 D4).
// They were written as CHARACTERIZATION tests against `shell()` before the
// extraction and are unchanged here except for the receiver: same inputs, same
// expected outputs. That is what makes the extraction a refactor — the
// assertions predate it and did not move an inch.
import { test } from "node:test";
import assert from "node:assert/strict";
import { WBProject } from "../assets/ui/wb-project.ts";

// The module keeps no state, so one import serves every test.
const wb = WBProject;

test("repoLabel shows the daemon's project name, never a path- key", () => {
  // A repo with no remote is keyed `path-<hash>` (ADR-0008 D7); the daemon
  // names it by its folder (#332). The label is that name's last segment.
  assert.equal(wb.repoLabel({ slug: "path-9f2a1c", name: "widget", path: "C:\\src\\widget" }), "WIDGET");
  assert.equal(wb.repoLabel({ slug: "owner/path-utils", name: "owner/path-utils" }), "PATH-UTILS");
  assert.equal(wb.repoLabel({ slug: "owner/repo", name: "owner/repo" }), "REPO");
  // A row from a daemon older than `name`: the slug stands.
  assert.equal(wb.repoLabel({ slug: "owner/repo" }), "REPO");
});

test("projectTitle names a remoteless repo by its full folder, a forge repo by its slug", () => {
  assert.equal(
    wb.projectTitle({ slug: "path-9f2a1c", name: "widget", path: "C:/src/widget" }),
    "C:/src/widget",
  );
  assert.equal(wb.projectTitle({ slug: "owner/repo", name: "owner/repo", path: "C:/src/repo" }), "owner/repo");
  assert.equal(
    wb.rowTitle({ slug: "path-9f2a1c", name: "widget", path: "/home/me/widget", branch: "main" }),
    "/home/me/widget · main",
  );
});

test("rowTitle says branch and dirtiness for a local repo, environment for a peer", () => {
  assert.equal(
    wb.rowTitle({ slug: "owner/repo", branch: "main", dirty: false }),
    "owner/repo · main",
  );
  assert.equal(
    wb.rowTitle({ slug: "owner/repo", branch: "main", dirty: true }),
    "owner/repo · main (uncommitted changes)",
  );
  // A repo whose branch has not been read yet says only what it knows.
  assert.equal(wb.rowTitle({ slug: "owner/repo", branch: "" }), "owner/repo");
  // A peer row is a different fact: the environment, and never the branch.
  assert.equal(
    wb.rowTitle({ slug: "owner/repo", daemon: true, env: "WSL: Ubuntu-22.04", branch: "main" }),
    "owner/repo · WSL: Ubuntu-22.04",
  );
});

test("rowTitle and the branch chip name the commit of a detached HEAD", () => {
  const detached = { slug: "o/r", branch: "", head: { kind: "detached", sha: "abc1234" }, dirty: false };
  assert.equal(wb.rowTitle(detached), "o/r · abc1234");
  assert.equal(wb.chipLabel(detached, null, null), "abc1234");
  assert.equal(
    wb.rowTitle({ slug: "o/r", branch: "main", head: { kind: "branch", name: "main" }, dirty: false }),
    "o/r · main",
  );
});

test("canSwitchBranch and branchChipTitle refuse an unreachable repo", () => {
  assert.equal(wb.canSwitchBranch({ state: "ok" }), true);
  assert.equal(wb.canSwitchBranch({ state: "offline" }), false);
  assert.equal(
    wb.branchChipTitle({ state: "offline", branch: "main" }),
    "Could not switch the branch: the project cannot be reached.",
  );
  assert.equal(
    wb.branchChipTitle({ state: "ok", branch: "main", dirty: false }),
    "Switch branch: main",
  );
  assert.equal(
    wb.branchChipTitle({ state: "ok", branch: "main", dirty: true }),
    "Switch branch (uncommitted changes): main",
  );
  // NEGATIVE CONTROL for the extraction itself: `branchChipTitle` used to reach
  // its gate through `this.canSwitchBranch`. It now calls the module-local one,
  // and the two must still be the SAME rule — a chip that offers a switch the
  // row refuses is the defect this pins.
  for (const state of ["ok", "offline", "unknown"]) {
    const p = { state, branch: "main" };
    const offers = !wb.branchChipTitle(p).startsWith("Could not switch the branch");
    assert.equal(offers, wb.canSwitchBranch(p), `the chip and the gate disagree for ${state}`);
  }
});

test("issueUrl builds a link only from a github remote", () => {
  assert.equal(
    wb.issueUrl("https://github.com/owner/repo.git", 42),
    "https://github.com/owner/repo/issues/42",
  );
  // The SSH form, and the trailing-slash form, resolve the same.
  assert.equal(
    wb.issueUrl("git@github.com:owner/repo.git", 42),
    "https://github.com/owner/repo/issues/42",
  );
  assert.equal(
    wb.issueUrl("https://github.com/owner/repo/", 42),
    "https://github.com/owner/repo/issues/42",
  );
  // NEGATIVE CONTROL: null, not a guessed URL. A non-GitHub forge and a repo
  // with no remote must each yield nothing to link to — a link that 404s is
  // worse than no link.
  assert.equal(wb.issueUrl("https://gitlab.com/owner/repo.git", 42), null);
  // `github.com` inside another host's name or path is not GitHub.
  assert.equal(wb.issueUrl("https://github.com.evil.example/owner/repo", 42), null);
  assert.equal(wb.issueUrl("https://evil.example/github.com/owner/repo", 42), null);
  assert.equal(wb.issueUrl("", 42), null);
  assert.equal(wb.issueUrl(null, 42), null);
  assert.equal(wb.issueUrl(undefined, 42), null);
});

test("isGitHubRemote is true only when github.com is the remote's host", () => {
  assert.equal(wb.isGitHubRemote("https://github.com/owner/repo.git"), true);
  assert.equal(wb.isGitHubRemote("git@github.com:owner/repo.git"), true);
  assert.equal(wb.isGitHubRemote("ssh://git@github.com/owner/repo"), true);
  // NEGATIVE CONTROL: `github.com` inside another host's name or path.
  assert.equal(wb.isGitHubRemote("https://github.com.evil.example/owner/repo"), false);
  assert.equal(wb.isGitHubRemote("https://evil.example/github.com/owner/repo"), false);
  assert.equal(wb.isGitHubRemote("https://gitlab.com/owner/repo.git"), false);
  assert.equal(wb.isGitHubRemote(null), false);
});

// The Files bar's checkout chip shows once the repo has a worktree — an
// unanswered listing (`null`: an older daemon, a failed read) or an empty one
// is "no worktrees", and the bar stays as it was before #403.
test("hasWorktrees is true only for a listing with at least one worktree", () => {
  assert.equal(wb.hasWorktrees(null), false);
  assert.equal(wb.hasWorktrees({ primary: "/p", worktrees: [] }), false);
  assert.equal(wb.hasWorktrees({ primary: "/p" }), false);
  assert.equal(wb.hasWorktrees({ worktrees: "nope" }), false);
  assert.equal(wb.hasWorktrees({ primary: "/p", worktrees: [{ name: "wt-a" }] }), true);
});

test("worktreeCreateRow offers the row for a new name once the listing arrived, even an empty one", () => {
  // The first worktree must be creatable from the picker (#405): an EMPTY
  // listing still yields the row. `base` and `name` are what the label says.
  assert.deepEqual(wb.worktreeCreateRow({ primary: "C:/r", worktrees: [] }, "main", " wt-a "), {
    label: "Create worktree “wt-a” from main",
    base: "main",
    name: "wt-a",
  });
  assert.equal(wb.worktreeCreateRow({ primary: "C:/r", worktrees: [{ name: "wt-a" }] }, "feat/x", "wt-b").base, "feat/x");
  // NEGATIVE CONTROLS: no daemon answer → no row, the static shell stays
  // byte-identical; a malformed listing is not an answer either.
  assert.equal(wb.worktreeCreateRow(null, "main", "x"), null);
  assert.equal(wb.worktreeCreateRow({ worktrees: "nope" }, "main", "x"), null);
  // A detached base has no branch to cut from: no row, not a dead end.
  assert.equal(wb.worktreeCreateRow({ primary: "C:/r", worktrees: [] }, "HEAD", "x"), null);
  assert.equal(wb.worktreeCreateRow({ primary: "C:/r", worktrees: [] }, "", "x"), null);
  // A name the daemon would refuse, or one already taken, offers nothing:
  // the refusal would only say what the row can already see.
  const ok = (name) => wb.worktreeCreateRow({ primary: "C:/r", worktrees: [{ name: "wt-a" }] }, "main", name);
  for (const bad of ["", "  ", "-x", "a/b", "a\\b", "C:", ".", "..", "wt-a", "teste 2", "a~b", "x.lock", "a@{b"]) {
    assert.equal(ok(bad), null, JSON.stringify(bad));
  }
});

test("maskWorktreeName takes out every character the daemon would refuse", () => {
  const m = wb.maskWorktreeName;
  assert.equal(m("teste 2"), "teste2");
  assert.equal(m("a/b\\c:d~e^f?g*h[i"), "abcdefghi");
  assert.equal(m("a\tb\u0007c"), "abc");
  assert.equal(m("--.x"), "x");
  assert.equal(m("a..b...c"), "a.b.c");
  assert.equal(m("a@{b"), "a@b");
  for (const good of ["wt-b", "feat-x", "fix_1", "v1.2", "a@b", ""]) {
    assert.equal(m(good), good, JSON.stringify(good));
  }
  // Idempotent, and what it keeps the problem check does not refuse for a
  // character (only the end-of-name cases stay for the submit).
  for (const raw of ["teste 2", "-a..b@{c", " x/y "]) {
    assert.equal(m(m(raw)), m(raw));
    assert.equal(wb.worktreeNameProblem({ worktrees: [] }, m(raw)), "", JSON.stringify(raw));
  }
});

test("worktreeNameProblem says why the daemon would refuse a name, and nothing for a good one", () => {
  // The rules are the daemon's `well_shaped_ref` plus one path segment: every
  // name refused here is one `worktree.add` would answer with a bare
  // "the request was not valid".
  const listing = { primary: "C:/r", worktrees: [{ name: "wt-a" }] };
  const why = (name) => wb.worktreeNameProblem(listing, name);
  for (const good of ["wt-b", " feat-x ", "fix_1", "v1.2"]) {
    assert.equal(why(good), "", JSON.stringify(good));
  }
  assert.equal(why(""), "Enter a name.");
  assert.equal(why("teste 2"), "The name cannot contain spaces. Use “-” instead.");
  assert.equal(why("-x"), "The name cannot start with “-”.");
  assert.equal(why("a/b"), "The name cannot contain “/”.");
  assert.equal(why("a?b"), "The name cannot contain “?”.");
  assert.equal(why("a\u0007b"), "The name cannot contain control characters.");
  assert.equal(why("a..b"), "The name cannot contain “..”.");
  assert.equal(why("a@{b"), "The name cannot contain “@{”.");
  assert.equal(why("@"), "The name cannot be “@”.");
  assert.equal(why(".x"), "The name cannot start or end with “.”.");
  assert.equal(why("x.lock"), "The name cannot end with “.lock”.");
  assert.equal(why("wt-a"), "A worktree named “wt-a” already exists.");
});

test("worktreeNameProblem refuses a name that ends with a dot, and takes any name before a listing answered", () => {
  assert.equal(wb.worktreeNameProblem({ worktrees: [] }, "x."), "The name cannot start or end with “.”.");
  assert.equal(wb.worktreeNameProblem(null, "wt-a"), "", "no listing: no worktree is taken");
  assert.equal(wb.worktreeNameProblem({ worktrees: [{ name: "wt-a" }] }, "wt-b"), "");
  assert.equal(wb.worktreeNameProblem({ worktrees: [{ name: "wt-a" }] }, "wt-a"), "A worktree named “wt-a” already exists.");
});

test("chipIcon draws a folder only for a selected worktree", () => {
  assert.equal(wb.chipIcon(null), "git-branch");
  assert.equal(wb.chipIcon(""), "git-branch");
  assert.equal(wb.chipIcon("wt-a"), "folder-git-2");
});

test("chipLabel names the worktree's branch, never the primary's", () => {
  // The chip follows the SELECTED checkout (#406, ADR-0063 §4): with none it
  // is the project's branch as before; with one it is the worktree's branch
  // read from the worktree.list entry — `HEAD` for a detached one — and the
  // bare name until the listing lands (the checkout chip beside it names the
  // tree once the listing is there, so the name is not repeated).
  assert.equal(wb.chipLabel({ branch: "main" }, null, null), "main");
  assert.equal(
    wb.chipLabel({ branch: "main" }, "wt-a", { primary: "C:/r", worktrees: [{ name: "wt-a", branch: "wt-a" }] }),
    "wt-a",
  );
  assert.equal(
    wb.chipLabel({ branch: "main" }, "wt-a", { primary: "C:/r", worktrees: [{ name: "wt-a", branch: "" }] }),
    "HEAD",
  );
  assert.equal(wb.chipLabel({ branch: "main" }, "wt-a", null), "wt-a");
  // NEGATIVE CONTROL: a listing that does not carry the selected name must
  // not borrow the PRIMARY's branch — `main` would name a branch the
  // worktree is not on.
  assert.equal(
    wb.chipLabel({ branch: "main" }, "wt-a", { primary: "C:/r", worktrees: [{ name: "wt-b", branch: "wt-b" }] }),
    "wt-a",
  );
  assert.equal(wb.chipLabel({ branch: "main" }, "", null), "main");
});

test("the chip's tooltip and dirty dot describe the selected worktree, not the primary (#407)", () => {
  // The switch lands in the selected worktree, so its tooltip names THAT
  // tree's branch and its dirtiness comes from the listing; the primary's
  // `p.dirty` and `p.branch` must not leak beside a worktree name.
  const p = { state: "ok", branch: "main", dirty: true };
  const clean = { primary: "C:/r", worktrees: [{ name: "wt-a", branch: "side", dirty: false }] };
  const dirty = { primary: "C:/r", worktrees: [{ name: "wt-a", branch: "side", dirty: true }] };
  assert.equal(wb.branchChipTitle(p, "wt-a", clean), "Switch branch: side · wt-a");
  assert.equal(wb.branchChipTitle(p, "wt-a", dirty), "Switch branch (uncommitted changes): side · wt-a");
  assert.equal(wb.chipDirty(p, "wt-a", clean), false, "a dirty primary does not dot a clean worktree");
  assert.equal(wb.chipDirty(p, "wt-a", dirty), true);
  assert.equal(wb.chipDirty({ ...p, dirty: false }, "wt-a", dirty), true);
  // No selection: exactly as before.
  assert.equal(wb.branchChipTitle(p, null, null), "Switch branch (uncommitted changes): main");
  assert.equal(wb.chipDirty(p, null, null), true);
  assert.equal(wb.chipDirty({ ...p, dirty: false }, null, null), false);
  // Selection with no listing yet: the bare name, never the primary's branch,
  // and no dot (nothing is known).
  assert.equal(wb.branchChipTitle(p, "wt-a", null), "Switch branch: wt-a");
  assert.equal(wb.chipDirty(p, "wt-a", null), false);
  // Unreachable wins over everything.
  assert.equal(
    wb.branchChipTitle({ ...p, state: "offline" }, "wt-a", dirty),
    "Could not switch the branch: the project cannot be reached.",
  );
});

test("checkoutAfter drops the selection only on unknown checkout", () => {
  // The one reply that means "the worktree is gone" resets the selection;
  // any other error (a missing file, a refused write) keeps it.
  assert.equal(wb.checkoutAfter("wt-a", { status: "error", message: "unknown checkout" }), null);
  assert.equal(wb.checkoutAfter("wt-a", { status: "ok" }), "wt-a");
  assert.equal(wb.checkoutAfter("wt-a", { status: "error", message: "not found" }), "wt-a");
  assert.equal(wb.checkoutAfter("wt-a", { status: "error", reason: "not found" }), "wt-a");
  assert.equal(wb.checkoutAfter("wt-a", null), "wt-a");
  assert.equal(wb.checkoutAfter(null, { status: "error", message: "unknown checkout" }), null);
});

test("checkoutAfterListing drops the selection when the listing no longer carries it", () => {
  // The listing is the truth after a remove: a `branch kept` reply is an error
  // whose directory is gone, so the status cannot decide — the re-read does.
  assert.equal(wb.checkoutAfterListing("wt-a", { primary: "p", worktrees: [{ name: "wt-b" }] }), null);
  assert.equal(wb.checkoutAfterListing("wt-a", { primary: "p", worktrees: [{ name: "wt-a" }] }), "wt-a");
  // A listing that never answered says nothing and keeps the selection.
  assert.equal(wb.checkoutAfterListing("wt-a", null), "wt-a");
  assert.equal(wb.checkoutAfterListing("wt-a", { primary: "p" }), "wt-a");
  assert.equal(wb.checkoutAfterListing(null, { primary: "p", worktrees: [{ name: "wt-a" }] }), null);
});

const s = (state) => ({ agent_state: state ? { state, since: "t" } : undefined });

// ADR-0059: the many-sessions fold. `waiting` outranks everything (the agent
// is asking), `working` the rest, `unknown` beats `done`; rows without a
// state say nothing; no state at all is `null`.
test("agentStateOf ranks waiting over working over unknown over done", () => {
  assert.equal(wb.agentStateOf([]), null);
  assert.equal(wb.agentStateOf([s(null), { agent: "console" }]), null);
  assert.equal(wb.agentStateOf([s("done")]), "done");
  assert.equal(wb.agentStateOf([s("done"), s("unknown")]), "unknown");
  assert.equal(wb.agentStateOf([s("unknown"), s("working")]), "working");
  assert.equal(wb.agentStateOf([s("working"), s("waiting"), s("done")]), "waiting");
  assert.equal(wb.agentStateOf([s("bogus")]), null, "an unknown word is no state");
});

test("agentStateOf ranks a silent console first", () => {
  const silent = { agent_state: { source: "silent", reason: "r", since: "t" } };
  const waiting = { agent_state: { state: "waiting", since: "t" } };
  assert.equal(wb.agentStateOf([waiting, silent]), "silent");
  assert.equal(wb.agentStateOf([silent]), "silent");
  assert.deepEqual(wb.worktreeStates([{ name: "primary", primary: true }], [waiting, silent]), { primary: "silent" });
});

test("agentDotOf shows the reason of a console with no state source", () => {
  const block = { source: "none", reason: "This project has its own Codex hooks.", since: "t" };
  assert.deepEqual(wb.agentDotOf(block), { state: "silent", detail: "This project has its own Codex hooks." });
});

// The dot per worktree row: sessions join rows on `checkout` (`primary` is
// the sessions with none); a row with no session has no entry.
test("worktreeStates joins the repo's sessions to its rows by checkout", () => {
  const rows = [
    { name: "primary", primary: true },
    { name: "wt-a", primary: false },
    { name: "wt-b", primary: false },
  ];
  const mine = [
    { id: 1, agent_state: { state: "working", since: "t" } },
    { id: 2, checkout: "wt-a", agent_state: { state: "done", since: "t" } },
    { id: 3, checkout: "wt-a", agent_state: { state: "waiting", since: "t" } },
    { id: 4, checkout: "wt-c", agent_state: { state: "waiting", since: "t" } },
  ];
  assert.deepEqual(wb.worktreeStates(rows, mine), { primary: "working", "wt-a": "waiting" });
  assert.deepEqual(wb.worktreeStates(rows, []), {});
  assert.deepEqual(wb.worktreeStates([], mine), {});
});

test("a repo row that is not current shows its last value and the time of its read", () => {
  const title = wb.rowTitle({
    slug: "owner/repo",
    branch: "main",
    dirty: false,
    current: false,
    readAt: new Date(2020, 11, 12, 14, 3, 9).toISOString(),
  });
  assert.equal(title, "owner/repo · main (not current, read at 12 Dec 2020, 14:03)");
});

test("a current repo row shows no stale mark", () => {
  const read = { slug: "owner/repo", branch: "main", dirty: true, readAt: new Date(2020, 11, 12, 14, 3, 9).toISOString() };
  const expected = "owner/repo · main (uncommitted changes)";
  assert.equal(wb.rowTitle({ ...read, current: true }), expected);
  assert.equal(wb.rowTitle(read), expected);
});

test("agentDotOf says why a done agent stopped", () => {
  const limit = wb.agentDotOf({ state: "done", since: "", stopped: "limit" });
  assert.deepEqual(limit, { state: "done", detail: "usage limit reached" });
  const error = wb.agentDotOf({ state: "done", since: "", stopped: "error" });
  assert.equal(error.detail, "the last turn failed");
});
