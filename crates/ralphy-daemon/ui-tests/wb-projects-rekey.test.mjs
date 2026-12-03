// Unit tests for assets/ui/wb-projects-rekey.ts: the open project after a
// read of the local projects, and the store's `hasOpen`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { openAfterRead } from "../assets/ui/wb-projects-rekey.ts";
import { projectsStore } from "../assets/ui/wb-projects-store.ts";
import { loadShell } from "./harness.mjs";

const repo = (slug, former_slugs) => ({ slug, former_slugs });

test("the open project follows a re-key to its new slug", () => {
  const repos = [repo("owner/other"), repo("owner/repo", ["path-3f2a"])];
  assert.equal(openAfterRead("path-3f2a", repos), "owner/repo");
});

test("the open project stays when its row is still listed", () => {
  assert.equal(openAfterRead("owner/repo", [repo("owner/repo")]), "owner/repo");
});

test("the open project closes a project that is gone", () => {
  assert.equal(openAfterRead("path-3f2a", [repo("owner/repo")]), null);
});

test("an open peer project is left for the fleet read", () => {
  const ref = "01KYZ8Q3W4E5R6T7Y8V9J0P1A2/owner/repo";
  assert.equal(openAfterRead(ref, []), ref);
});

test("hasOpen is false while the open slug names no row", () => {
  const store = projectsStore();
  store.setProjects([{ slug: "owner/repo" }]);
  store.setOpen("path-3f2a");
  assert.equal(store.hasOpen(), false);
  store.setOpen("owner/repo");
  assert.equal(store.hasOpen(), true);
});

test("a read that re-keys the open project sends workbench:project-changed", async () => {
  const sent = [];
  const { state } = loadShell({
    window: {
      addEventListener: () => {},
      dispatchEvent: (e) => {
        if (e.type === "workbench:project-changed") sent.push(e.detail);
        return true;
      },
    },
  });
  const realFetch = globalThis.fetch;
  globalThis.fetch = (url) => {
    const rows = String(url).endsWith("/api/repos")
      ? [{ slug: "owner/repo", former_slugs: ["path-3f2a"], reachable: true }]
      : [];
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(rows) });
  };
  try {
    state.$store.projects.setOpen("path-3f2a");
    await state.$store.projects.loadRepos({ git: false });
  } finally {
    globalThis.fetch = realFetch;
  }
  assert.equal(state.$store.projects.openSlug, "owner/repo");
  assert.deepEqual(sent, [{ slug: "owner/repo", previous: "path-3f2a" }]);
});

test("peer selection and live dots follow canonical sessions in either read order", async () => {
  const host = "01KYZ8Q3W4E5R6T7Y8V9J0P1A2";
  const peer = "01KYZ8Q3W4E5R6T7Y8V9J0P1A3";
  const old = `${peer}/path-old`;
  const current = `${peer}/owner/new`;
  const cases = [
    { name: "peer-hosted", daemon: peer, follows: true },
    { name: "locally hosted free console", daemon: host, follows: true },
    { name: "unknown host", daemon: "", follows: false },
    { name: "another host", daemon: host, changed: { daemon_id: peer }, follows: false },
    { name: "another session", daemon: host, changed: { id: 8 }, follows: false },
    { name: "another record", daemon: host, changed: { record: "other" }, follows: false },
    { name: "another project host", daemon: host,
      changed: { repo: `${host}/owner/new` }, follows: false },
    { name: "ambiguous session", daemon: host, duplicate: true, follows: false },
  ];
  const reads = cases.flatMap(fixture =>
    [true, false].map(fleetFirst => ({ ...fixture, fleetFirst })));
  for (const fixture of reads) {
    const { fleetFirst } = fixture;
    const { state } = loadShell();
    const store = state.$store.projects;
    const previous = { id: 7, daemon_id: fixture.daemon, repo: old, record: "record" };
    const canonical = { ...previous, repo: current, agent_state: { state: "working" },
      ...fixture.changed };
    const sessions = [
      { id: 7, daemon_id: fixture.daemon === peer ? host : peer,
        repo: "owner/local", record: "record" },
      canonical,
      ...(fixture.duplicate ? [{ ...canonical, repo: `${peer}/owner/other` }] : []),
    ];
    store.setOpen(old);
    store.liveSessions = [previous];
    const realFetch = globalThis.fetch;
    globalThis.fetch = (url) => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(
      String(url).endsWith("/api/fleet") ? { peers: [], repos: [{ local: false, daemon_id: peer,
        key: current, slug: "owner/new", name: "New", reachable: true }] } : sessions) });
    const label = `${fixture.name}, fleet first: ${fleetFirst}`;
    try {
      if (fleetFirst) await store.loadFleet();
      await store.refreshLive();
      if (!fleetFirst) await store.loadFleet();
      assert.equal(store.openSlug, fixture.follows ? current : old, label);
      assert.equal(store.hasOpen(), fixture.follows, label);
      assert.deepEqual(store.liveSessions, sessions, label);
      assert.deepEqual(store.projects.map(p => store.repoRef(p)), [current], label);
      if (canonical.repo === current) assert.equal(store.projects[0].state, "live", label);
    } finally { globalThis.fetch = realFetch; }
  }
});
