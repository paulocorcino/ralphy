// The federated sidebar's grouping fold (ADR-0052 §5, issue #349).
//
// PURE: rows + peers in, groups out. No DOM, no fetch, no Alpine — so the one
// rule that matters (the same `owner/repo` on two daemons is two rows in two
// groups, never one row that overwrote the other) is testable in node.
//
// Named `WBFleet`/`fleetGroups` on purpose: `peer` is already taken in this UI
// by the detached-fence link (`peerFold`, `peer-lost`), which is a different
// thing entirely.
//
// Loaded by the shell AND by the two detached popups, and required by the node
// table — hence the UMD wrapper `wb-session-route.ts` already uses.

import type { Project } from "./wb-project.ts";

// A row this daemon owns. Peer rows carry `daemon` (the peer's daemon_id);
// local rows never do, which is what makes "local" a property of the data
// rather than a flag someone has to remember to set.
/** What the fold reads of a project row (`Project` in `wb-project.ts`). */
// A row from a test or an older daemon may lack its environment and daemon name.
type Row = Pick<Project, "daemon" | "key" | "slug" | "os" | "peerState"> &
  Partial<Pick<Project, "env" | "daemonName">>;
/** A peer of `/api/fleet` (`PeerView` in `routes/api_fleet.rs`). */
export type FleetPeer = {
  daemon_id: string;
  name: string;
  avatar: string;
  environment: string;
  os: string;
  state: string;
  diagnosis: string;
  nudgeable: boolean;
  /** Set when this daemon reaches the peer through an `ssh` tunnel it holds. */
  tunnel: boolean;
  destination?: string;
  identity_file?: string;
  /** `<name>.local` when the tunnel reaches the host there, not at `destination`. */
  address_in_use?: string;
  /** The Ralphy version of the peer, and how it stands against what this computer sends. */
  version?: string;
  update?: "older" | "same" | "newer" | "unknown";
  /** Its consoles can be Always on; an older daemon does not say. */
  keeps_always_on?: boolean;
};
/** This daemon as `/api/fleet` names it (`this` in `routes/api_fleet.rs`). */
export type FleetThis = { daemon_id: string; daemon_name: string; environment: string; os: string };
/** What a group knows of its environment before its rows. */
type GroupSeed = {
  environment: string;
  os: string;
  daemon: string;
  name: string;
  state: string;
  diagnosis: string;
  nudgeable: boolean;
  tunnel: boolean;
  local: boolean;
  /** The peer keeps which of its consoles are Always on; undefined when not known. */
  keepsAlwaysOn?: boolean | undefined;
};
/** A sidebar group: the local rows or one peer environment. */
export type Group = GroupSeed & {
  key: string;
  rows: Project[];
  /** Set once every group is built. */
  header?: boolean;
  showName?: boolean;
};

/** A peer as the fold reads it: a test or an older daemon may omit the two flags. */
type PeerIn = Omit<FleetPeer, "nudgeable" | "tunnel"> & { nudgeable?: boolean; tunnel?: boolean };

// The text, or `fallback` when there is none or it is empty.
export function textOr(text: string | null | undefined, fallback: string): string {
  return text == null || text === "" ? fallback : text;
}

function isLocal(row: Row) {
  return row.daemon === undefined || row.daemon === "";
}

function groupKey(row: Row) {
  // A row that is not local has `daemon` set: it names the peer.
  return textOr(row.daemon, "local");
}

function repoRef(row: Row) {
  return textOr(row.key, row.slug);
}

function isPeerRef(ref: string | null | undefined) {
  const value = ref ?? "";
  const slash = value.indexOf("/");
  if (slash < 0) return false;
  const head = value.slice(0, slash);
  return /^[0-9A-HJKMNP-TV-Z]{26}$/u.test(head);
}

// Group `repos` by the daemon that owns them, attaching each peer's name and
// state from `peers` (the `/api/fleet` peer list). A peer that contributed no
// rows still gets a group: an unreachable environment must be visible as an
// environment, not vanish because it could not be asked for repos.
//
// `self` is this daemon (`/api/fleet` `this`); an older daemon sends none.
//
// Order: local first, then peers by environment then name — stable, so the
// sidebar does not reshuffle between polls.
function fleetGroups(
  repos: readonly Project[] | null | undefined,
  peers: readonly PeerIn[] | null | undefined,
  self?: FleetThis | null,
) {
  const rows = repos ?? [];
  const peerList = peers ?? [];

  const groups = new Map<string, Group>();
  const ensure = (key: string, seed: GroupSeed) => {
    const known = groups.get(key);
    if (known) return known;
    const made: Group = Object.assign({ key: key, rows: [] as Project[] }, seed);
    groups.set(key, made);
    return made;
  };

  for (const row of rows) ensure(groupKey(row), rowSeed(row)).rows.push(row);

  for (const p of peerList) applyPeer(ensure(p.daemon_id, peerSeed(p)), p);
  // This computer keeps its header, and its meter, even with no project
  // and no peer (ADR-0107 D14).
  if (self) ensure("local", selfSeed(self));

  const out = Array.from(groups.values());
  out.sort((a, b) => {
    if (a.local !== b.local) return a.local ? -1 : 1;
    const byEnv = a.environment.localeCompare(b.environment);
    if (byEnv !== 0) return byEnv;
    return a.daemon.localeCompare(b.daemon);
  });
  markHeaders(out);
  return out;
}

// What a group knows of its environment from its first row.
function rowSeed(row: Row): GroupSeed {
  return {
    environment: row.env ?? "",
    os: row.os ?? "",
    daemon: row.daemon ?? "",
    // A local group has no entry in the peer list, so its name has to
    // come off the row — which `loadFleet` stamps from `/api/fleet`.
    name: isLocal(row) ? (row.daemonName ?? "") : "",
    state: isLocal(row) ? "local" : (row.peerState ?? ""),
    diagnosis: "",
    nudgeable: false,
    tunnel: false,
    local: isLocal(row),
  };
}

// What the local group knows of this daemon when it has no rows.
function selfSeed(self: FleetThis): GroupSeed {
  return {
    environment: self.environment,
    os: self.os,
    daemon: "",
    name: self.daemon_name,
    state: "local",
    diagnosis: "",
    nudgeable: false,
    tunnel: false,
    local: true,
  };
}

// What a group knows of a peer that gave no rows.
function peerSeed(p: PeerIn): GroupSeed {
  return {
    environment: p.environment || "",
    os: "",
    daemon: p.daemon_id,
    name: "",
    state: "",
    diagnosis: "",
    nudgeable: false,
    tunnel: false,
    local: false,
  };
}

// The peer list is authoritative about the peer; the rows only carry what
// a row needs. A row-derived state is a fallback, never an override.
function applyPeer(g: Group, p: PeerIn) {
  g.environment = p.environment || g.environment;
  g.os = p.os || g.os;
  g.name = p.name || "";
  g.state = p.state || g.state;
  g.diagnosis = p.diagnosis || "";
  g.nudgeable = p.nudgeable === true;
  g.tunnel = p.tunnel === true;
  // Not known before the peer gave its version.
  g.keepsAlwaysOn = p.version === undefined ? undefined : p.keeps_always_on === true;
}

// Every group shows its header, a fleet of one too; mark which headers name their daemon.
function markHeaders(out: Group[]) {
  // The header names the environment. The daemon's name only tells two
  // daemons in ONE environment apart; anywhere else it restates the
  // environment in other words (`WSL: Ubuntu-22.04 wsl-ubuntu`).
  const perEnv = new Map<string, number>();
  for (const g of out) perEnv.set(g.environment, (perEnv.get(g.environment) ?? 0) + 1);
  for (const g of out) {
    g.header = true;
    // A tunnel peer's header already carries its name (`groupHost`).
    g.showName = !g.tunnel && g.name !== "" && (perEnv.get(g.environment) ?? 0) > 1;
  }
}

// The header names a peer on another machine before its OS release
// (`svrapp · Ubuntu 24.04`): the release alone would not say which machine
// it is. "" for every other group: a WSL peer's environment already names
// its distro, and the local group is the machine the operator sits at.
function groupHost(group: Group | null | undefined) {
  return group && group.tunnel && group.name ? group.name : "";
}

// The name a sentence uses for a peer: its machine name when it has one,
// else its environment. "" for no group.
function peerName(group: Group | null | undefined) {
  return textOr(groupHost(group), group?.environment ?? "");
}

// The header's environment: the OS release, or `WSL: <distro>`.
function groupLabel(group: Group | null | undefined) {
  return group ? group.environment : "";
}

// The header's connection glyph, or "" for none. The local group gets none:
// it is the machine the operator is sitting at. A reachable peer is `plugged`
// (an inline glyph in index.html); every other state — asleep, unreachable, unauthorized,
// version-mismatch, refused, malformed — is `unplug`, and the state's word
// moves to the tooltip, where `groupTitle` puts it.
function stateIcon(group: Group | null | undefined) {
  if (!group || group.local) return "";
  return group.state === "reachable" ? "plugged" : "unplug";
}

// Whether the glyph paints as a fault. `asleep` is exempt: WSL stopping an
// idle distro is the ordinary course of a day, and painting it red would cry
// wolf on every visit. `tunnel-closed` is exempt for the same reason: a VPN
// drop closes the tunnel, and the daemon is already opening it again.
function stateFault(group: Group) {
  return (
    stateIcon(group) !== "" &&
    group.state !== "reachable" &&
    group.state !== "asleep" &&
    group.state !== "tunnel-closed"
  );
}

// The header's tooltip: what the glyph and the hidden name no longer print.
// Two of the daemon's state codes (peer/client.rs, api_fleet.rs) as the
// words the tooltip shows. The compare sites above keep the codes.
const STATE_WORD: Record<string, string> = {
  "version-mismatch": "version mismatch",
  malformed: "unreadable",
  "tunnel-closed": "reconnecting",
  "tunnel-silent": "not answering",
};

// A peer state as words; a state with no entry is already a word.
function stateWord(state: string | null | undefined) {
  const code = state ?? "";
  return STATE_WORD[code] ?? code;
}

// The state words a header's tooltip shows; "" for the local group or no state.
function shownState(group: Partial<Group>): string {
  const state = group.state ?? "";
  if (group.local === true || state === "") return "";
  return STATE_WORD[state] ?? state;
}

function groupTitle(group: Partial<Group> | null | undefined) {
  if (!group) return "";
  const parts = [];
  if (group.name !== undefined && group.name !== "") parts.push(group.name);
  const state = shownState(group);
  if (state !== "") parts.push(state);
  const head = parts.join(" · ");
  if (group.diagnosis === undefined || group.diagnosis === "") return head;
  return head ? head + " — " + group.diagnosis : group.diagnosis;
}

// The daemon_id at the head of a peer ref, or "" when the ref is local.
function refDaemon(ref: string | null | undefined) {
  return isPeerRef(ref) ? String(ref).slice(0, String(ref).indexOf("/")) : "";
}

// A peer ref MINUS its routing head: what the operator calls the repo.
//
// The `daemon_id` at the head of a peer ref is a ROUTING key (ADR-0052 §5) —
// it is what makes the same `owner/repo` on two daemons two rows, and it stays
// on the wire untouched. It is not a name, and printing it as one is how a WSL
// project came to be titled `01KY…/owner/repo`. Local refs pass through: a
// remoteless `path-<hash>` slug and an `owner/repo` alike, because `isPeerRef`
// only matches a ULID head.
function refSlug(ref: string | null | undefined) {
  const value = ref ?? "";
  return isPeerRef(value) ? value.slice(value.indexOf("/") + 1) : value;
}

// What a surface that prints NOTHING ELSE shows for a ref: the slug, plus the
// environment that owns it.
//
// Stripping the head alone would make `owner/repo` on two daemons read
// identically — the environment is what carries the distinction the ULID was
// carrying, in the words the operator already uses. A local ref never gets a
// suffix: its environment is the machine they are sitting at. A surface that
// ALREADY names the environment (a console title) calls `refSlug` instead, or
// it would say it twice.
function refLabel(ref: string | null | undefined, environment?: string | null) {
  const slug = refSlug(ref);
  if (!isPeerRef(ref) || environment == null || environment === "") return slug;
  return slug + " · " + environment;
}

// Whether a nudge could plausibly fix this group's state.
//
// ONLY the two states a nudge answers: `asleep` (WSL stopped the distro) and
// `unreachable` (it is up and its daemon is not). Every other non-reachable
// state is a verdict a nudge cannot touch — `unauthorized` is a rotated token,
// `version-mismatch` is an upgrade, `refused` is a bad descriptor, `malformed`
// is not a peer at all — and offering to wake them would promise a fix that
// cannot arrive.
function wakeable(group: Group | null | undefined) {
  if (!group || group.local || !group.nudgeable) return false;
  return group.state === "asleep" || group.state === "unreachable";
}

// Whether installing this computer's Ralphy on the host could fix this group's
// state: a host this daemon reaches over SSH that speaks another protocol. A
// WSL peer is updated with the workbench, and other states need no install.
function updatable(group: Group | null | undefined) {
  if (!group || group.local || !group.tunnel) return false;
  return group.state === "version-mismatch";
}

// Whether the projects of this group can be opened. A peer that is not
// `reachable` cannot serve a tree, so its rows are shown but stay closed. A
// peer with no state yet (the fleet list has not arrived) counts as
// available, so the sidebar does not grey out on every page load.
function available(group: Group | null | undefined) {
  if (!group || group.local) return true;
  return !group.state || group.state === "reachable";
}

// The system a daemon runs on. It picks the icon at the head of a group.
// `os` is the daemon's own OS family (peer.rs `PeerDescriptor::os`). A
// descriptor written before that field has only its environment label, and
// that older label is `Windows`, `Linux`, `macOS`, `WSL: <distro>`, or the
// raw OS name (peer.rs `environment_label`).
const SYSTEMS = ["windows", "linux", "macos"];
function system(os: string | null | undefined, environment: string | null | undefined) {
  if (os != null && SYSTEMS.includes(os)) return os;
  const e = environment ?? "";
  if (e === "Linux" || e.indexOf("WSL") === 0) return "linux";
  if (e === "macOS") return "macos";
  if (e === "Windows") return "windows";
  return "other";
}

// The native root of a peer's project. A peer that predates the field serves
// none, and its `path` is then the best root there is.
function peerRoot(row: { root?: string | null; path?: string | null }) {
  return textOr(row.root, row.path ?? "");
}

// The note under a headed group with no row: "" when it has rows or no
// header. A search that hides every row is not an empty machine, and a peer
// that is not reachable has unknown projects, not none. The header's tooltip
// carries the diagnosis.
function emptyNote(group: Group, searching: boolean) {
  if (group.header !== true || group.rows.length > 0) return "";
  if (group.state === "version-mismatch") return "Update Ralphy";
  if (group.state === "malformed") return "Cannot be read";
  if (!available(group)) return "Disconnected";
  return searching ? "No matching projects" : "No projects";
}

export const WBFleet = {
  peerRoot: peerRoot,
  emptyNote: emptyNote,
  stateWord: stateWord,
  fleetGroups: fleetGroups,
  system: system,
  repoRef: repoRef,
  isPeerRef: isPeerRef,
  refDaemon: refDaemon,
  refSlug: refSlug,
  refLabel: refLabel,
  wakeable: wakeable,
  updatable: updatable,
  available: available,
  stateIcon: stateIcon,
  stateFault: stateFault,
  groupTitle: groupTitle,
  groupLabel: groupLabel,
  groupHost: groupHost,
  peerName: peerName,
};
