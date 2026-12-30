// Unit tests for assets/ui/wb-fleet.ts — imports the real module with no DOM.
// Lives OUTSIDE assets/ui on purpose: lib.rs embeds all of assets/ui into the
// daemon binary via include_dir!, so a test there would ship.
import { test } from "node:test";
import assert from "node:assert/strict";
import { WBFleet } from "../assets/ui/wb-fleet.ts";
import { runHostVerb } from "../assets/ui/wb-projects-fleet.ts";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const LOCAL_ROW = { key: "01ABC/owner/repo", slug: "owner/repo", path: "C:/Dev/repo" };
const PEER_ROW = {
  key: "01XYZ/owner/repo",
  slug: "owner/repo",
  path: "/home/p/repo",
  daemon: "01XYZ",
  env: "WSL: Ubuntu-22.04",
  peerState: "reachable",
};
const PEER = {
  daemon_id: "01XYZ",
  name: "wsl-box",
  avatar: "🐺",
  environment: "WSL: Ubuntu-22.04",
  state: "reachable",
  diagnosis: "peer WSL: Ubuntu-22.04 answered the handshake",
  nudgeable: true,
};

test("the same slug on two daemons is two rows in two groups", () => {
  const groups = WBFleet.fleetGroups([LOCAL_ROW, PEER_ROW], [PEER]);
  assert.equal(groups.length, 2);
  assert.equal(groups[0].local, true, "local sorts first");
  assert.equal(groups[0].rows.length, 1);
  assert.equal(groups[1].daemon, "01XYZ");
  assert.equal(groups[1].rows.length, 1);
  // Neither row was overwritten by the other: both paths survive.
  assert.equal(groups[0].rows[0].path, "C:/Dev/repo");
  assert.equal(groups[1].rows[0].path, "/home/p/repo");
  assert.equal(groups[1].environment, "WSL: Ubuntu-22.04");
  assert.equal(groups[1].name, "wsl-box");
});

test("an unreachable peer's group still carries its rows", () => {
  const down = Object.assign({}, PEER, {
    state: "unreachable",
    diagnosis: "peer WSL: Ubuntu-22.04 did not answer (connection refused)",
  });
  const downRow = Object.assign({}, PEER_ROW, { peerState: "unreachable" });
  const groups = WBFleet.fleetGroups([LOCAL_ROW, downRow], [down]);
  const peerGroup = groups.find((g) => g.daemon === "01XYZ");
  assert.ok(peerGroup, "the peer must still be a group");
  assert.equal(peerGroup.state, "unreachable");
  assert.equal(peerGroup.rows.length, 1, "its repos stay listed");
  assert.match(peerGroup.diagnosis, /WSL: Ubuntu-22\.04/u);
});

const says = (extra) => WBFleet.fleetGroups([], [{ ...PEER, ...extra }])[0].keepsAlwaysOn;

test("a group knows if its peer keeps Always on, once the peer gave its version", () => {
  assert.equal(says({ version: "v2", keeps_always_on: true }), true);
  assert.equal(says({ version: "v1" }), false);
  assert.equal(says({ keeps_always_on: false }), undefined);
});

test("a peer that contributed no rows is still a group", () => {
  const groups = WBFleet.fleetGroups([LOCAL_ROW], [Object.assign({}, PEER, { state: "unauthorized" })]);
  assert.equal(groups.length, 2);
  const peerGroup = groups.find((g) => g.daemon === "01XYZ");
  assert.equal(peerGroup.rows.length, 0);
  assert.equal(peerGroup.state, "unauthorized");
});

const group = (state, extra) =>
  Object.assign({ daemon: "01XYZ", local: false, nudgeable: true, state: state }, extra);

test("only the states a nudge can answer offer to wake", () => {
  const { wakeable } = WBFleet;
  for (const state of ["asleep", "unreachable"]) {
    assert.equal(wakeable(group(state)), true, `${state} must be wakeable`);
  }
  // A nudge cannot rotate a token, upgrade a daemon, fix a descriptor, or make a
  // non-descriptor into a peer. Offering to wake these promises a fix that can
  // never arrive, and the operator would keep clicking it.
  for (const state of ["reachable", "unauthorized", "version-mismatch", "refused", "malformed"]) {
    assert.equal(wakeable(group(state)), false, `${state} must not offer a wake`);
  }
  assert.equal(
    wakeable(group("asleep", { nudgeable: false })),
    false,
    "a peer that announced no distro has nothing to wake it with",
  );
  assert.equal(wakeable(group("asleep", { local: true })), false, "this daemon is not its own peer");
  assert.equal(wakeable(null), false);
});

const reachableGroup = (state, extra) => Object.assign({ daemon: "01XYZ", local: false, state: state }, extra);

test("only a reachable peer, or one not yet heard of, has projects that open", () => {
  const { available } = WBFleet;
  assert.equal(available(reachableGroup("reachable")), true);
  assert.equal(available(reachableGroup("")), true, "the fleet list has not arrived yet");
  assert.equal(available(reachableGroup("", { local: true })), true, "this daemon always answers its own rows");
  for (const state of ["asleep", "unreachable", "unauthorized", "version-mismatch", "refused", "malformed", "tunnel-closed", "tunnel-silent"]) {
    assert.equal(available(reachableGroup(state)), false, `${state} must not open`);
  }
});

test("a peer ref names the daemon to wake, a local one names none", () => {
  const { refDaemon } = WBFleet;
  assert.equal(refDaemon("01ARZ3NDEKTSV4RRFFQ69G5FAV/owner/repo"), "01ARZ3NDEKTSV4RRFFQ69G5FAV");
  assert.equal(refDaemon("owner/repo"), "", "a local slug has no daemon at its head");
  assert.equal(refDaemon(null), "");
});

test("every group shows its environment header, in a fleet of one too", () => {
  // [case, rows, peers, expected header per group]
  const rows = [
    ["a fleet of one", [LOCAL_ROW], [], [true]],
    ["two environments", [LOCAL_ROW, PEER_ROW], [PEER], [true, true]],
  ];
  for (const [name, fleetRows, peers, want] of rows) {
    const groups = WBFleet.fleetGroups(fleetRows, peers);
    assert.deepEqual(
      groups.map((g) => g.header),
      want,
      name,
    );
  }
  assert.equal(WBFleet.fleetGroups([LOCAL_ROW], [])[0].state, "local");
});

// ---- the environment header ------------------------------------------------
// The header prints the environment; the daemon's name, the state's word and
// the diagnosis move to the tooltip, and the state becomes a plug glyph.

test("a daemon's name shows only when two groups share an environment", () => {
  const local = Object.assign({}, LOCAL_ROW, { env: "Windows", daemonName: "anvil" });
  const distinct = WBFleet.fleetGroups([local, PEER_ROW], [PEER]);
  assert.deepEqual(
    distinct.map((g) => g.showName),
    [false, false],
    "`WSL: Ubuntu-22.04 wsl-box` says the environment twice",
  );
  const twin = { daemon_id: "01AAA", name: "twin-box", environment: "WSL: Ubuntu-22.04", state: "reachable" };
  const shared = WBFleet.fleetGroups([local, PEER_ROW], [PEER, twin]);
  assert.deepEqual(
    shared.map((g) => [g.name, g.showName]),
    [
      ["anvil", false],
      ["twin-box", true],
      ["wsl-box", true],
    ],
    "two daemons in one environment are told apart by name",
  );
  // A nameless daemon has nothing to disambiguate with.
  const nameless = Object.assign({}, twin, { name: "" });
  assert.equal(
    WBFleet.fleetGroups([PEER_ROW], [PEER, nameless]).find((g) => g.daemon === "01AAA").showName,
    false,
  );
});

const glyphGroup = (state, extra) => Object.assign({ local: false, state: state }, extra);

test("the state glyph: none for local, plugged for reachable, unplug for the rest", () => {
  const { stateIcon, stateFault } = WBFleet;
  assert.equal(stateIcon(glyphGroup("local", { local: true })), "", "the local group is the machine you are at");
  assert.equal(stateIcon(glyphGroup("reachable")), "plugged");
  assert.equal(stateFault(glyphGroup("reachable")), false);
  assert.equal(stateIcon(glyphGroup("asleep")), "unplug");
  assert.equal(stateFault(glyphGroup("asleep")), false, "an idle distro is not a fault");
  for (const state of ["unreachable", "unauthorized", "version-mismatch", "refused", "malformed", ""]) {
    assert.equal(stateIcon(glyphGroup(state)), "unplug", `${state || "(none)"} is disconnected`);
    assert.equal(stateFault(glyphGroup(state)), true, `${state || "(none)"} is a fault`);
  }
  assert.equal(stateFault(glyphGroup("local", { local: true })), false);
  assert.equal(stateIcon(null), "");
  assert.equal(stateFault(null), false);
});

test("the header tooltip carries what the header no longer prints", () => {
  const { groupTitle } = WBFleet;
  assert.equal(
    groupTitle({ local: false, name: "wsl-box", state: "reachable", diagnosis: "" }),
    "wsl-box · reachable",
  );
  assert.equal(
    groupTitle({ local: false, name: "wsl-box", state: "unauthorized", diagnosis: "token rejected" }),
    "wsl-box · unauthorized — token rejected",
  );
  // The local group's state is the literal `local` — a word the tooltip skips.
  assert.equal(groupTitle({ local: true, name: "anvil", state: "local", diagnosis: "" }), "anvil");
  assert.equal(groupTitle({ local: false, name: "", state: "", diagnosis: "why" }), "why");
  assert.equal(groupTitle(null), "");
});

test("the order peers arrive in does not change the grouping", () => {
  const other = { daemon_id: "01AAA", name: "debian-box", environment: "WSL: Debian", state: "reachable" };
  const otherRow = {
    key: "01AAA/owner/x",
    slug: "owner/x",
    daemon: "01AAA",
    env: "WSL: Debian",
    peerState: "reachable",
  };
  const forward = WBFleet.fleetGroups([LOCAL_ROW, PEER_ROW, otherRow], [PEER, other]);
  const reversed = WBFleet.fleetGroups([otherRow, PEER_ROW, LOCAL_ROW], [other, PEER]);
  assert.deepEqual(
    forward.map((g) => g.key),
    reversed.map((g) => g.key),
  );
});

test("a missing repos or peers list is not a crash", () => {
  const fleet = WBFleet;
  assert.deepEqual(fleet.fleetGroups(), []);
  assert.equal(fleet.fleetGroups(null, [PEER]).length, 1);
});

const SELF = { daemon_id: "01ME", daemon_name: "anvil", environment: "Windows 11", os: "windows" };

test("with peers and no local row, this daemon still has its headed group", () => {
  const groups = WBFleet.fleetGroups([PEER_ROW], [PEER], SELF);
  assert.deepEqual(
    groups.map((g) => [g.local, g.environment, g.os, g.header, g.rows.length]),
    [
      [true, "Windows 11", "windows", true, 0],
      [false, "WSL: Ubuntu-22.04", "", true, 1],
    ],
  );
  // CONTROL: an older daemon sends no self. Alone, this daemon keeps its
  // header too: wb-machine-meter.test.mjs.
  assert.equal(WBFleet.fleetGroups([PEER_ROW], [PEER]).length, 1);
});

test("repo refs keep local slugs and use peer keys", () => {
  const fleet = WBFleet;
  assert.equal(fleet.repoRef({ slug: "owner/repo" }), "owner/repo");
  assert.equal(
    fleet.repoRef({
      key: "01ARZ3NDEKTSV4RRFFQ69G5FAW/owner/repo",
      slug: "owner/repo",
    }),
    "01ARZ3NDEKTSV4RRFFQ69G5FAW/owner/repo",
  );
});

test("peer refs require a Crockford ULID head", () => {
  const fleet = WBFleet;
  assert.equal(fleet.isPeerRef("owner/repo"), false);
  assert.equal(fleet.isPeerRef("01ARZ3NDEKTSV4RRFFQ69G5FAW"), false);
  assert.equal(fleet.isPeerRef("01ARZ3NDEKTSV4RRFFQ69G5FAW/owner/repo"), true);
  assert.equal(fleet.isPeerRef("01PEERA/repo"), false);
});

// ---- the ref → slug fold (ADR-0052 §5) --------------------------------------
// A peer ref carries a `<daemon_id>/` routing head. `refSlug` strips it and
// `refLabel` re-attaches the environment in its place. Both were UNTESTED until
// a review found the only occurrence of `refSlug` in this suite was a
// hand-written stub in wb-console.test.mjs — so a broken fold passed everywhere.

test("refSlug strips a ULID routing head and nothing else", () => {
  const wb = WBFleet;
  assert.equal(wb.refSlug("01ARZ3NDEKTSV4RRFFQ69G5FAZ/owner/repo"), "owner/repo");
  // A plain local ref has no head to strip.
  assert.equal(wb.refSlug("owner/repo"), "owner/repo");
  // NEGATIVE CONTROL, and the reason this is a ULID test and not a "first
  // segment" test: an owner genuinely named like a path segment must survive.
  // A stub that took `slice(-2)` would pass the peer case above and silently
  // eat the owner here.
  assert.equal(wb.refSlug("acme/team/repo"), "acme/team/repo");
  assert.equal(wb.refSlug("owner/path-9f2a1c"), "owner/path-9f2a1c");
  // Crockford base32: no I, L, O or U. A 26-char head that is not a ULID is not
  // a head.
  assert.equal(wb.refSlug("ILOUILOUILOUILOUILOUILOUIL/owner/repo"), "ILOUILOUILOUILOUILOUILOUIL/owner/repo");
  // Wrong length is not a ULID either.
  assert.equal(wb.refSlug("01ARZ3NDEKTSV4RRFFQ69G5FA/owner/repo"), "01ARZ3NDEKTSV4RRFFQ69G5FA/owner/repo");
  // Absent input yields the empty string, never "null" or "undefined".
  assert.equal(wb.refSlug(null), "");
  assert.equal(wb.refSlug(), "");
  assert.equal(wb.refSlug(""), "");
});

test("refLabel appends the environment only for a peer", () => {
  const wb = WBFleet;
  const peer = "01ARZ3NDEKTSV4RRFFQ69G5FAZ/owner/repo";
  assert.equal(wb.refLabel(peer, "WSL: Ubuntu-22.04"), "owner/repo · WSL: Ubuntu-22.04");
  // A local ref takes no environment segment even when one is offered — the
  // environment is what the stripped ULID was there to say, and a local repo
  // never had one.
  assert.equal(wb.refLabel("owner/repo", "WSL: Ubuntu-22.04"), "owner/repo");
  // A peer whose environment has not been announced yet shows the slug alone,
  // not a trailing separator.
  assert.equal(wb.refLabel(peer, null), "owner/repo");
  assert.equal(wb.refLabel(peer, ""), "owner/repo");
});

const TUNNEL_PEER = {
  daemon_id: "01TUNNELPEER0000000000000A",
  name: "svrapp",
  avatar: "🐙",
  environment: "Linux",
  state: "reachable",
  diagnosis: "",
  nudgeable: false,
  tunnel: true,
};

test("a tunnel peer's header is its name and its OS; a WSL peer's stays its distro", () => {
  const wb = WBFleet;
  const groups = wb.fleetGroups([LOCAL_ROW, PEER_ROW], [PEER, TUNNEL_PEER]);
  const tunnel = groups.find((g) => g.daemon === TUNNEL_PEER.daemon_id);
  assert.equal(tunnel.tunnel, true);
  assert.equal(wb.groupHost(tunnel), "svrapp");
  assert.equal(wb.groupLabel(tunnel), "Linux");
  assert.equal(tunnel.showName, false, "the name is already in the header");
  const wsl = groups.find((g) => g.daemon === PEER.daemon_id);
  assert.equal(wsl.tunnel, false);
  assert.equal(wb.groupHost(wsl), "", "a WSL peer's distro already says which one");
  assert.equal(wb.groupLabel(wsl), "WSL: Ubuntu-22.04");
  // A nameless tunnel peer has nothing to add to its OS.
  assert.equal(wb.groupHost(Object.assign({}, tunnel, { name: "" })), "");
});

test("a group takes its OS from its rows, and the peer list wins", () => {
  const { fleetGroups } = WBFleet;
  const local = Object.assign({}, LOCAL_ROW, { os: "windows" });
  const row = Object.assign({}, PEER_ROW, { os: "" });
  const peer = Object.assign({}, PEER, { os: "linux" });
  const groups = fleetGroups([local, row], [peer]);
  assert.equal(groups.find((g) => g.local).os, "windows");
  assert.equal(groups.find((g) => g.daemon === PEER.daemon_id).os, "linux");
});

const hostGroup = (state) => ({ local: false, state: state, name: "svrapp", tunnel: true, diagnosis: "" });

test("a closed tunnel is grey and reconnecting; a silent daemon behind it is a fault", () => {
  const { stateIcon, stateFault, groupTitle } = WBFleet;
  assert.equal(stateIcon(hostGroup("tunnel-closed")), "unplug");
  assert.equal(stateIcon(hostGroup("tunnel-silent")), "unplug");
  assert.equal(stateFault(hostGroup("tunnel-closed")), false, "a VPN drop is not a fault");
  assert.equal(stateFault(hostGroup("tunnel-silent")), true);
  assert.ok(groupTitle(hostGroup("tunnel-closed")).includes("reconnecting"));
  assert.ok(groupTitle(hostGroup("tunnel-silent")).includes("not answering"));
});

// pin: each group header draws its system icon and label and opens no menu —
// the header is only markup, and node runs no Alpine over it.
test("every group header shows its system's icon and the group label, and has no menu", () => {
  const html = readFileSync(join(import.meta.dirname, "../assets/ui/index.html"), "utf8");
  const start = html.indexOf('class="env-group"');
  assert.ok(start >= 0, "no .env-group in index.html");
  const labelAt = html.indexOf('class="env-label"', start);
  const head = html.slice(start, html.indexOf(">", labelAt) + 1);
  // The icon is drawn for every group, not only a tunnel peer's.
  assert.doesNotMatch(head, /g\.tunnel/u, head);
  for (const os of ["windows", "macos", "linux", "other"]) {
    assert.ok(head.includes(`$store.projects.osOf(g) === '${os}'`), os);
  }
  assert.ok(head.includes('<use href="#os-linux">'), "the penguin");
  assert.ok(html.includes('<symbol id="os-linux"'), "the penguin's symbol");
  const label = html.slice(labelAt, html.indexOf("</span></span>", labelAt));
  assert.ok(label.includes('x-text="$store.projects.groupHostPrefix(g)"'), label);
  assert.ok(label.includes('x-text="$store.projects.groupLabel(g)"'), label);
  const header = html.slice(start, html.indexOf('<template x-for="p in g.rows"', start));
  assert.doesNotMatch(header, /group-menu|contextmenu|showGroupMenu/u);
});

test("a group's system comes from its OS, whatever its label says", () => {
  const { system } = WBFleet;
  assert.equal(system("linux", "Ubuntu 24.04"), "linux");
  assert.equal(system("linux", "WSL: Ubuntu-22.04"), "linux");
  assert.equal(system("macos", "macOS 15"), "macos");
  assert.equal(system("windows", "Windows"), "windows");
});

test("a descriptor without an OS falls back to its older environment label", () => {
  const { system } = WBFleet;
  assert.equal(system("", "Linux"), "linux");
  assert.equal(system(undefined, "WSL: Ubuntu-22.04"), "linux");
  assert.equal(system("", "macOS"), "macos");
  assert.equal(system("", "Windows"), "windows");
  assert.equal(system("", "freebsd"), "other");
  assert.equal(system("", "unknown"), "other");
  assert.equal(system("", ""), "other");
  assert.equal(system("freebsd", "FreeBSD 14.1"), "other", "no icon for an OS Ralphy does not ship");
});

const sshGroup = (state, extra) => Object.assign({ daemon: "01XYZ", local: false, tunnel: true, state: state }, extra);

test("only an SSH host on another protocol offers to update", () => {
  const { updatable } = WBFleet;
  assert.equal(updatable(sshGroup("version-mismatch")), true);
  // A WSL peer is updated with the workbench; other states need no install.
  assert.equal(updatable(sshGroup("version-mismatch", { tunnel: false })), false);
  for (const state of ["reachable", "unreachable", "unauthorized", "tunnel-closed", "malformed"]) {
    assert.equal(updatable(sshGroup(state)), false, `${state} must not offer an update`);
  }
  assert.equal(updatable(null), false);
});

test("a peer's project root is the peer's own root, else its path", () => {
  assert.equal(WBFleet.peerRoot({ root: "/mnt/c/Dev/cactus", path: "/mnt/c/Dev/cactus/" }), "/mnt/c/Dev/cactus");
  assert.equal(WBFleet.peerRoot({ root: null, path: "/home/forge" }), "/home/forge");
  assert.equal(WBFleet.peerRoot({}), "");
});

const seed = (g) => ({ environment: g.environment, os: g.os, daemon: g.daemon, name: g.name, state: g.state, local: g.local });

// A row may come with no environment, OS or daemon name: each reads "" in its
// group, the local group's state is "local", and a peer's is "" until the
// peer list says more.
test("a row with no environment, OS or daemon name gives a group of empty words", () => {
  const peerRow = { key: "01XYZ/owner/repo", slug: "owner/repo", daemon: "01XYZ" };
  const [local, peer] = WBFleet.fleetGroups([LOCAL_ROW, peerRow], []);
  assert.deepEqual(seed(local), { environment: "", os: "", daemon: "", name: "", state: "local", local: true });
  assert.deepEqual(seed(peer), { environment: "", os: "", daemon: "01XYZ", name: "", state: "", local: false });
});

test("a headed group with no row says it has no projects", () => {
  const wb = WBFleet;
  const empty = { header: true, rows: [] };
  assert.equal(wb.emptyNote(empty, false), "No projects");
  assert.equal(wb.emptyNote(empty, true), "No matching projects");
  assert.equal(wb.emptyNote({ header: true, rows: [LOCAL_ROW] }, false), "");
  assert.equal(wb.emptyNote({ header: false, rows: [] }, false), "", "a group with no header has no note");
});

// A headed peer group with no row, in `state`.
const emptyPeer = (state) => ({ header: true, rows: [], local: false, state });

test("an empty group of a peer that is not reachable says so, not 'No projects'", () => {
  const wb = WBFleet;
  assert.equal(wb.emptyNote(emptyPeer("tunnel-silent"), false), "Disconnected");
  assert.equal(wb.emptyNote(emptyPeer("version-mismatch"), false), "Update Ralphy");
  assert.equal(wb.emptyNote(emptyPeer("malformed"), false), "Cannot be read");
  assert.equal(wb.emptyNote(emptyPeer("reachable"), false), "No projects");
});

// One `host` verb on a fake daemon that answers with the given frames.
function hostVerbWith(frames) {
  globalThis.window = {
    WBDaemon: { spawn: (_verb, _payload, onStatus) => frames.forEach((f) => onStatus(f)) },
  };
  return runHostVerb("host.check", {});
}

test("a host verb that starts a process and exits 0 is not a failure", async () => {
  const failure = await hostVerbWith([
    { status: "spawned", pid: 7 },
    { status: "exited", code: 0 },
  ]);
  assert.equal(failure, null);
});

test("a host verb that is refused or exits non-zero is still a failure", async () => {
  assert.notEqual(await hostVerbWith([{ status: "error", message: "no" }]), null);
  const ended = await hostVerbWith([
    { status: "spawned", pid: 7 },
    { status: "exited", code: 2 },
  ]);
  assert.match(ended?.message, /code 2/u);
});
