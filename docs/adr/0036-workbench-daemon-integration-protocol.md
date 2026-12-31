# ADE↔daemon integration: a verb registry over one protocol

Status: accepted (design interview 2026-07-13; implemented).

Extended by ADR-0070 (proposed): §8 splits state by lifetime; ADR-0070 decides who owns each fact the ADE shows, when it is read again, and how a failed read shows.

Amended by ADR-0082 (proposed: the code drifted from §1's one connection; reads move to HTTP and the page holds one socket).

Amended by ADR-0105 (proposed): §2 gains a fifth effect class, **Engine**, a call to a container engine of the daemon's own machine, made by the daemon directly; its verbs are under the `engine.` name space.

Amended by ADR-0099 (accepted: the repo id is fixed and the project identity is an attribute; it replaces the `former_slugs` key mapping of the 2026-09-16 amendment, decision 3, and the 2026-10-15 amendment. The alias code is removed, `/api/repos` and `/api/fleet` name the repo id `id`, and the peer protocol is version 6).

Amended by ADR-0055 (the Write class gains `image.write`) and ADR-0059 (§8: `SessionInfo` gains `agent_state`), in addition to the dated amendments below.

Amended by ADR-0069: §3 allows the daemon read-only git facts through the shared `ralphy-git-read` crate, and nothing else.

The mock ADE shell (`mocks/workbench-shell/`) needs a real backend: the
browser must drive the resident **daemon** (ADR-0032), and the daemon must reach
each repo's **run**, **config**, and forge state — always *through* `ralphy` in
the repo's context, never by touching the repo itself. The mock already fixes the
UI half of the seam (`workbench:action` out, `ralphy:run-event` in; see
`docs/WORKBENCH-BUILD-GUIDE.md`) and the daemon already fixes the wire half
(the tagged-frame codec in `protocol.rs`, the closed dispatch vocabulary in
`dispatch.rs`). This ADR fixes the *contract between them* before the
implementation slices: one integration method, so adding a capability is a table
row, not a new endpoint.

Vocabulary (**Daemon**, **ADE session**, **Forge query**, **Repo
registry**, run-lock) is defined in [CONTEXT.md](../../CONTEXT.md) and
[ADR-0032](./0032-daemon-mode-supervised-launcher.md); this document records the
decisions that extend ADR-0032 §6 without reopening it.

## Decision

### 1. One envelope, one registry: capabilities are rows, not routes

The daemon already carries a transport-agnostic request/response envelope —
`Command { id, verb, payload }` over channel tag `0x02` (`protocol.rs`). This ADR
promotes it to *the* RPC surface: every browser gesture that is not raw terminal
I/O or a presence heartbeat is a `Command`, correlated by `id`.

The closed `dispatch::Verb` enum (today: `run`/`triage`/`push`) generalizes into a
**verb registry** — a table mapping each verb to an **effect class** (§2) and,
for the classes that reach the repo, a *fixed* `ralphy` invocation template. The
table, not the client, chooses the argv; the argv is derived only from the verb
(the `&'static`-argv guarantee of `dispatch.rs`, widened but not weakened). Adding
a capability is adding one row here plus (for a new Mutate) one `ralphy`
subcommand — never a new axum route, a new WebSocket, or client-composed command
lines. This is the whole point: it collapses "N ad-hoc routes" into one dispatch
table, so the backend grows by data, not by surface.

**Rejected: a second WebSocket per capability** (one for the tree, one for runs,
…). The tagged-frame codec already multiplexes channels over one connection; a
socket per feature multiplies teardown logic and connection state for no gain.

### 2. Effect classes: the class, not the daemon, chooses the mechanism

Every verb is one of four effect classes, and the class alone decides whether the
daemon acts directly or delegates to `ralphy`:

- **Native** — the daemon's own state: list/close/reattach **sessions**,
  identity, presence, registry. No repo involved.
- **Observe** — read-only projection of the **working tree as OS bytes**: list a
  directory, read a file's contents, watch for change. Carries **no repo
  semantics** (no git, no issues, no config resolution), so the daemon does it
  **directly** — the same species as the `reachable` `stat` in `/api/repos` and
  the PTY multiplexing it already owns. See §3 for the boundary and §4 for the
  watcher. `runs.list` joins this class: it reads the repo's run-snapshot
  documents from `.ralphy/runstate/` and classifies each by its header pid
  ([ADR-0047](./0047-run-state-snapshot-channel.md) §9) — bytes on disk, no repo
  semantics, no spawn.
- **Query** — read-only requests whose answer requires `ralphy`'s **judgment**:
  the judged queue, an issue's thread, resolved config. Backed by a fixed
  `ralphy … --json` spawn; the daemon collects stdout and answers on the same
  `id`. This is ADR-0032 §6's **forge query** family, generalized. `ralphy
  issues --format json` (and `issues show <n> --format json`) already back the
  first verbs; issue-body-plus-comments is a declared gap (see Consequences).
- **Spawn** — the run-triggering verbs `run`/`triage`/`push`: a detached, blessed
  `ralphy` child that keeps its own lifecycle (the teardown invariant of
  `dispatch.rs`). Already built; unchanged.
- **Mutate** — a write to repo state: `config.set`/`config.unset`,
  `branch.switch`/`branch.create`, `label.set`. Each is a **new `ralphy`
  subcommand** (never the daemon shelling out to `git`/`gh`), and each is
  **run-lock-aware** (§5).

The division rule is one sentence: **if a verb needs to *understand* or *write*
the repo, it is a `ralphy` invocation; if it only reads OS bytes or the daemon's
own state, the daemon does it directly.**

**Rejected: routing tree navigation through a per-read `ralphy` spawn.** Tree
expansion is the IDE's most frequent gesture; paying a process cold-start per
click (git resolution, etc.) would make navigation sluggish. Observe reads carry
no semantics, so the spawn buys nothing.

### 3. Boundary refinement: the daemon may *observe* the working tree, never *interpret or mutate* the repo

ADR-0032 keeps the daemon a launcher that reaches runs only by spawning `ralphy`,
never importing the core. That rule is about **repo semantics** (git, issues,
labels, config, the run loop), not about reading bytes from disk — the daemon
already `stat`s paths for reachability. This ADR states the line explicitly, so
the file-tree feature does not look like a violation:

> The daemon **may observe** the working tree as OS bytes — list directories,
> read file contents, watch for change events. It **may not interpret or mutate**
> the repo — git, issues, labels, config, plan.md meaning — which stays a
> `ralphy` invocation.

"Observe" sits in the same class as the PTY plumbing: OS mechanics, vendor- and
semantics-neutral. "Interpret/mutate" stays `ralphy`'s.

**Rejected: a resident `ralphy watch` child per open repo** streaming tree deltas
to the daemon. It would honor a purity the real boundary does not require, at the
cost of one more resident process and lifecycle per repo — pure overhead.

### 4. The file-tree watcher: event-driven, lazy, cached, coalesced

Live tree updates use `notify` (per-OS backend: inotify / FSEvents /
ReadDirectoryChangesW), so idle cost is ~zero — but `notify`'s cost is in the
storm and the watch-descriptor count, and the naive recursive watch is the trap.
Four levers keep it cheap, and all four are load-bearing:

- **Lazy watch, matched to the UI's lazy-load.** The tree is a single-open
  accordion with lazy-loaded subfolders; watch a directory **only while it is
  expanded**, unwatch on collapse. The watch-set equals the visible-set — bounded
  by the screen, not by repo size. On Linux (one inotify descriptor per
  directory) this is the difference between tens of watches and tens of
  thousands. WSL runs its own native Linux daemon (ADR-0032 §3), so this is
  native inotify, never `\\wsl$` polling.
- **`ignore`-crate filtering.** Walk and watch gitignore-aware — never descend
  `node_modules`/`target`/`.git`/`.ralphy`. Reuses the semantics the core already
  honors (`ralphy-core`'s gitignore handling).
- **Debounce/coalesce** with `notify-debouncer-full`: a `git checkout`/build fires
  thousands of events; the debouncer delivers one settled batch after a quiet
  window and correlates renames. Without it, a checkout floods the socket.
- **Cache + deltas, push-nudge / pull-detail.** The daemon holds an in-memory
  tree snapshot per (repo × open dirs). On a settled batch it emits a **minimal**
  `tree.dirty { repo, path }` frame — **no tree payload** — and the browser pulls
  the subtree via `tree.list` (Observe) **only if that dir is visible**; an
  invisible nudge is dropped (refetch lazily on expand). The heavy data travels
  only for what is on screen; the event is a ping.

Lifecycle mirrors sessions (ADR-0032 §2): one watcher per (daemon, repo, dir-set),
**fanned out** to all attached browsers — never one watcher per connection. It
falls when the last client closes the project. A hard cap bounds total
descriptors; a monstrous expand degrades to `PollWatcher` rather than exhausting
the OS. The `notify` thread bridges to tokio by the **same reader-thread→channel
pattern the daemon already uses for the PTY** — no new concurrency model, the
async stack stays confined to `ralphy-daemon` (ADR-0032 §10).

### 5. Repo confinement and the security stance: an IDE, gated at the door

Observe reads (§2) let the daemon serve file contents to a browser, possibly over
a network bind. Two controls, and only two, are the security boundary — both hard:

- **Confinement.** Every resolved path is `canonicalize`d and asserted to be a
  prefix of the canonicalized repo root; anything outside is refused. This blocks
  path traversal (`../../.ssh/id_rsa`) **and** symlink escape (canonicalize
  resolves the link, the prefix check catches the escape) in one step. This is
  non-negotiable — without it the mini-IDE is a whole-disk reader.
- **The existing login.** Who may read is gated by ADR-0032 §4's auth
  (TOTP/token on a network bind; nothing on localhost). The control is *who
  enters*, not *what they read*.

Given those two, an authenticated operator reads the **whole repo, secrets
included** — exactly like VS Code opens your `.env`. This is a deliberate,
accepted trade-off: a mini-IDE that hides half the files is not the product, and
this is a **single-operator** tool.

**Rejected: a secret-content blacklist** (hide `.env`, `*.pem`, …). It fails open
(the one key you forget leaks) and it is the inverted mental model: `.env` is
gitignored *because* it is secret, so gitignore-based hiding is inconsistent by
construction. `.gitignore` filtering stays in §4 as **UX cleanliness only**
(hiding `node_modules`/`.git`/`.ralphy` noise) — **never** labelled a security
boundary. A file hidden from the listing is still readable if named; that is not
protection.

### 6. Mutate is run-lock-aware, and that awareness lives in `ralphy`

A Mutate that touches git — `branch.switch` while a run is committing on that
branch — corrupts the working tree. Two facts force the design: git is repo
semantics (so it is a `ralphy` verb, §2), and only `ralphy` owns the
repo-scoped `.ralphy/run.lock` (`runlock.rs`), which the daemon neither knows nor
should. Therefore:

> Every Mutate verb that touches git/repo state is a **new `ralphy` subcommand**
> that **inspects the run lock and refuses under `HeldAlive`**. The daemon spawns
> the verb and relays the refusal to the UI; it never runs `git`/`gh` itself.

The mock's current note that "the daemon runs the real `git checkout`" is
superseded by this: the daemon runs *`ralphy branch switch`*, which is
run-aware.

**Rejected: the daemon running `git`/`gh` directly** for speed. It is blind to
the run lock — the exact corruption path — and it crosses the §3 boundary. The
new subcommands are more work; the corruption is not negotiable.

### 7. Authorization stays binary; the justification is corrected

The Mutate verbs (`config.set`, `branch.switch`, `label.set`) are powers a
scheduled timer never fires, so ADR-0032 §6's original justification for binary
auth — "the daemon gains no power a cron timer lacks" — no longer holds. The
**conclusion survives, the reasoning is replaced**:

> Binary authorization holds because **Mutate ⊆ the powers an ADE session
> already grants**: an interactive agent session is a remote shell in practice
> (ADR-0032 §2), so switching a branch or writing config is *strictly less*
> than what "may open a session" already concedes. No verb widens the blast
> radius beyond the session.

This is a **single-operator** tool (no guests), so scoped/read-only roles are
overengineering and are not built. This ADR records the corrected justification;
it does **not** edit ADR-0032's text.

### 8. Three state planes, one connection; Phase 1 run feed is raw output

State is not one thing — it is three planes, kept separate exactly as the codec's
tags keep them separate:

- **Presence** (`0x03`) — daemon liveness; dies with the daemon.
- **Session** (`0x01` Terminal) — the PTY, tmux-model: survives a dropped
  WebSocket, the browser reattaches (ADR-0032 §2).
- **Run** — owned by the run, not the daemon (a Spawn child outlives the daemon).

For Phase 1 the Runs panel is fed by the **raw merged output** a daemon-spawned
run already streams over `/ws/command` (`status:"output"`, ADR-0032 §5 / issue #180). The mock's **structured** run feed (issue trail, plan viewer, phase glyphs
from `ralphy:run-event`) is **deferred to the events platform** (ADR-0019, Phase
2); no daemon-side CloudEvents relay is built now, so ADR-0032 §5 is not stretched.

*Note (2026-10-31, #830):* since #740 the run output streams on a spawn
channel of the page socket `/ws`, not on `/ws/command`. The daemon no longer
serves that route.

## Consequences

- **Adding a capability is a table row.** The verb registry + effect classes turn
  backend growth into data: one row (plus a `ralphy` subcommand for a new Mutate).
  The mock's `workbench:action` map and a ~40-line `wb-daemon.js` client are the
  whole browser-side integration; both are documented in
  `docs/WORKBENCH-BUILD-GUIDE.md`.
- **New `ralphy` subcommands** are required by §6: `branch switch`, `branch
  create`, `label set` — each run-lock-aware. This is the one place the low-impact
  package spends new CLI surface.
- **The Query family depends on `--json` surfaces.** `issues`/`cost` already emit
  JSON; the declared gap is an issue's **body + comments** (the Kanban's need,
  already flagged in BUILD-GUIDE) — a future read-only `ralphy` surface, not a
  daemon concern.
- **The new code is bounded**: generalize `dispatch::Verb` into the registry, the
  file-tree watcher (`notify` + `notify-debouncer-full` + `ignore`, new daemon
  deps), `wb-daemon.js`, and the three git Mutate subcommands. Everything else
  reuses the existing daemon routes, PTY plumbing, auth, and CLI.
- **ADR-0032 is extended, not reopened.** §6's command vocabulary grows the effect
  classes and the Observe/Query/Mutate families (additive); the boundary note
  (§3) and the corrected auth justification (§7) live here, referencing 0032.
- **Explicitly deferred (not decided here):** the structured run feed via the
  events platform (Phase 2), and moving schedule orchestration into the daemon
  (a future ADR revisiting 0032 §1's "launcher, not scheduler" — its robustness
  and missed-run/catch-up trade-offs are real and unowned). Phase 1 keeps
  `ralphy schedule`'s OS timers and the daemon-as-trigger, unchanged.

## Amendment (2026-12-03, issue #1135): a session names its hosting daemon

An id belongs to its hosting daemon, independently of its project. A local
free console can use a peer project and share its id with a console on that
peer. Session rows and announcements supply the authoritative `daemon_id`.

Close and id-based console opens accept optional `daemon`. A present value
selects only that host. The empty string selects an anonymous local daemon
only when its identity is absent; it is not the same as an omitted field.
A named local daemon requires its exact id. Other values must match a known
peer descriptor. Unknown or unavailable hosts are refused without fallback.
The selected host validates the id and any supplied project using the existing
canonical alias rule. An empty project is a literal project key, not omission.
Launch requests retain their existing routing and ignore `daemon`.

Without `daemon`, local project requests remain local. A peer project whose
id also matches a locally hosted console for that project is ambiguous and is
refused. Other legacy peer requests retain their routing. The browser carries
only a host read from a row or announcement through restore, reconnect, watch,
takeover, dormant wake and close; an unknown host stays omitted.

When forwarding an id request, the relay prefixes the project with the
receiving peer's own id and sends that id as `daemon`. The receiver removes
only its own prefix, then validates its own session. This also confines older
receivers that ignore `daemon`: their existing project routing resolves that
prefix locally. A peer descriptor names an identified daemon; anonymous local
daemons are not peer destinations. The peer protocol version is unchanged.

## Amendment (2026-07-13): the Write effect class — workspace byte-writes

The mock emits four gestures no §2 class covers: `save`, `create`, `rename`,
`delete` — writes of **working-tree OS bytes**. Observe is read-only by
definition; Mutate is *repo semantics* routed through a `ralphy` subcommand
(config, branch, label). An editor save is neither: it carries no repo meaning
the daemon would have to understand — it is the same species of operation as an
Observe read, pointed the other way. This amendment is **additive**; no frozen
section is reopened.

### The class

**Write** — a write of working-tree bytes: save a file's contents, create a
file/folder, rename, delete. The daemon performs it **directly**, under the
**same confinement as Observe** (§5: canonicalize + repo-root prefix, on *every*
path involved — a rename checks both source and destination). The §2 division
rule is extended by one word:

> if a verb needs to *understand* the repo, it is a `ralphy` invocation; if it
> only **reads or writes OS bytes** or the daemon's own state, the daemon does
> it directly.

§3's boundary sentence is refined accordingly: "interpret or mutate the repo"
means *repo semantics* — git state, issues, labels, config, plan.md meaning.
Writing a file's bytes inside the confined root is not that; it is what every
IDE does to an open working tree.

### Write does not consult the run lock

A byte-write proceeds regardless of `.ralphy/run.lock`. The lock guards
**repo-semantic transitions** that corrupt a run's assumptions wholesale — a
branch switch under a run's feet (§6) — not ordinary edits. An operator saving
a file from the ADE during a run is exactly an operator saving from VS
Code during a run: visible to the run, owned by the operator, and this is a
**single-operator** tool. Gating every save on the lock would make the editor
unusable for the duration of every run, for no corruption it actually prevents.

**Rejected: routing byte-writes through new `ralphy` file-op subcommands.** It
would spend a process cold-start per save, force `ralphy` to grow verbs with no
repo semantics (pure plumbing, against §2's whole point), and buy nothing: the
run-lock question is answered above, and confinement is enforced at the daemon
either way.

### Consequences of the amendment

- The verb registry gains the Write rows (`file.write`, `file.create`,
  `file.rename`, `file.copy`, `file.delete`); like Observe, they answer on the
  requesting `Command` id and never spawn.
- The confinement module is the shared kernel of Observe **and** Write; its
  test suite covers write-escape attempts (traversal, symlink, rename-across
  the boundary) as exhaustively as reads.
- Deletion stays a plain confined unlink/rmdir; any confirmation UX is the
  browser's job, not a daemon semantic.

## Amendment (2026-07-25, issue #300): the run-snapshot subscription

The `/ws/tree` socket carries a **second subscription kind**, so the live Runs
panel (ADR-0047 §9) reuses the watcher manager of §4 rather than introducing a
second push mechanism. A client sends `runs.watch { repo }` (the payload path is
ignored — the target dir is fixed) and `runs.unwatch { repo }`; a settled change
under that repo's snapshot dir is pushed as `runs.dirty { repo }`, and the
browser re-reads `runs.list`. Push discrimination is by the watched **rel dir**,
not by the verb that subscribed, so both kinds share ONE per-connection watched
list and one exactly-once teardown.

`.ralphy/runstate` is the ONE directory exempt from §4's "never descend
`.ralphy`" filter. Every repo ralphy touches gitignores `.ralphy/`, so without
the exemption the pump would drop every snapshot event and §9 of ADR-0047 could
not be built on this watcher at all. The exemption is a single constant
(`watch::RUNSTATE_REL`) matched on the event's parent dir, and is still gated on
the watch-set: nothing is watched that a client did not ask for.

Establishing that watch **creates** the directory when it is absent. This is a
named, bounded exception to §3's observe-never-mutate: `notify` errors on a
missing path, and a repo where `ralphy run` has never run has no snapshot dir —
so a first run started while the panel is open would stay invisible until the
operator reopened the project. What is created is an empty, gitignored directory
that ralphy itself owns; no repo content is written, read, or interpreted.

The consequence for the browser: a snapshot is **state**, not a log, so the
client applies it by replacement and the extra read on every (re)connect is free.
The client-side run-event fold and the demo advance control therefore have no
role in daemon mode and are reachable only from the static `file://` demo.

## Amendment (2026-07-25, issue #310): the run-completion nudge

The `/ws/tree` socket carries a **third push kind**, `changes.dirty { repo }`,
which is NOT fed by the §4 watcher. Its source is a daemon-wide broadcast the
Spawn path (§1) sends when a dispatched child exits: the daemon already sees
that exit, and a run that just touched the working tree is exactly when the
Changes count (issue #307) goes stale.

This push kind has **no subscription verb and no per-connection state**. Every
`/ws/tree` connection gets every nudge, and the browser filters by the repo
it currently has open — a nudge for another repo is a no-op it drops. The
alternative (a `changes.watch` / `changes.unwatch` pair) would add a teardown
obligation for a push that costs nothing to ignore.

Two boundaries hold. The §4 **watch-set is not widened**: it stays bounded by
what the browser expanded, so no repo-wide filesystem watch is established.
And **no timer is introduced**: the nudge is edge-triggered by the child exit,
not polled. The Changes count therefore stays a snapshot between events — a
tree change with no run and no manual refresh stays invisible by design.

The send lives inside the blocking wait task, not the socket `select!` loop, so
it fires on every exit path the daemon outlives — including the client-disconnect
and shutdown arms that abandon the socket while the run keeps living. A run that
outlives the daemon process itself is the one case with no nudge to send; the
browser's reconnect catch-up read covers it, with no operator action.

The nudge is scoped to the Spawn class. The Write verbs and the branch mutations
answer in-daemon and deliberately send NO nudge: their caller is the browser
itself, which already knows what it just wrote. The count they leave behind is
the same snapshot the manual refresh exists for.

## Amendment (2026-07-26, ADR-0049): Observe is not text-only

§2's Observe class reads "the working tree as OS bytes", and `file.read` — the
only reader built here — narrowed that to *text*. A second Observe reader,
`file.image`, serves an allowlisted image type as base64 for a `data:` URL, so
the ADE can display a `.png` instead of refusing it. The decision, the
rejected alternatives (a raw HTTP byte route; a fourth binary frame tag), the
media-type allowlist and the magic-byte check live in
[ADR-0049](./0049-workbench-serves-image-bytes.md). §5 is not reopened:
confinement is the same kernel and the escape→`not found` masking still holds.

## Amendment (2026-07-26, issue #327): the desk is a daemon-served resource

The **desk** — which consoles were open and where each window sat — moves out of
the browser's `localStorage` and into the daemon's global store, as
[ADR-0050](./0050-desk-layout-is-daemon-state.md) decides. An ADE session
already survives the browser; its window now does too, so opening the ADE
from a second machine restores the stage instead of cascading it.

Two REST endpoints join `/api/*`, behind the same auth guard as the rest of the
API (no new policy, no new exemption):

- `GET /api/desk` → the desk as `{ windows, fences }`, each in layout order. A
  missing or corrupt `desk.toml` answers `200 {"windows":[],"fences":[]}`: an
  unreadable layout costs a cascaded stage, not a daemon, so there is no error
  state for the shell to handle.
- `PUT /api/desk` → replaces the desk wholesale and answers `200` with the
  stored object. The daemon prunes each record type to its own cap (24 windows,
  12 fences, newest by `ts`), so the cap is enforced server-side rather than
  trusting the upload; the response is the post-prune truth in one round trip
  (last write wins — no ETag, no merge). A body that is not a
  `{ windows, fences }` object — including the pre-#340 bare array — is rejected
  before the store is touched.

The desk is a *typed* store (`desk.toml`, one `[[windows]]` table per record),
not an opaque blob, and lives beside `repos.toml` — same `$RALPHY_DAEMON_DIR`
rooting as the repo registry. Uploads are debounced and fire-and-forget in the
shell: a failed write costs a stale position, never the drag that triggered it.

## Amendment (2026-07-26): the tree shows gitignored files

§4's **`ignore`-crate filtering** bullet is narrowed to noise only: `tree.list`
and the watcher pump **no longer consult `.gitignore`/`.git/info/exclude`**. The
surviving filter is the fixed `HARD_EXCLUDE` list — `node_modules`, `target`,
`.git` — which is a *name* list, not a git decision, and stays because a repo
whose tree opens onto 40k transitive packages or git's own object store is
unusable for the reason the filter was invented.

The reason is the operator's day: the files that matter most while a run is
executing are precisely the ignored ones — `.ralphy/plan.md`, `.ralphy/runs/*`,
run logs, build output, a local `.env`. A mini-IDE that cannot open them is not
a mini-IDE. §5 already settled this stance for *reads* ("an authenticated
operator reads the whole repo, secrets included… a mini-IDE that hides half the
files is not the product") and already refused gitignore as a secret filter
("inconsistent by construction"). The listing filter was the same half-hidden
product arriving through the UX door: the file was readable if you knew its
name, and invisible if you did not. This amendment removes the inconsistency in
the direction §5 already chose.

**§5 is not reopened.** Confinement and the login remain the only two controls,
both untouched. Nothing becomes readable that was not readable before — only
*nameable without knowing the name*.

Three consequences, all accepted:

- **The watcher nudges on ignored paths.** The gitignore check in the pump goes
  with it, so an expanded build directory now pushes `tree.dirty` on every
  settled batch. §4's other three levers still hold the cost: the watch-set is
  still the expanded set (an operator who does not open `target/` pays nothing),
  the debouncer still coalesces a storm into one nudge, and the nudge still
  carries no payload.
- **`.ralphy/` becomes an ordinary directory in the tree**, which is what §4's
  "`.ralphy` is deliberately NOT in `HARD_EXCLUDE`" (issue #203) always intended;
  the gitignore filter had been quietly defeating it, since every repo ralphy
  touches ignores `.ralphy/`.
- **The `RUNSTATE_REL` exemption stops being an exemption.** The constant stays
  (the runs subscription still names that directory), but it no longer skips a
  filter that no longer exists.

**Rejected: a per-operator "show ignored files" toggle.** It buys a preference
where there is one operator and one answer, and it doubles the tree's truth —
the same path present or absent depending on hidden state, which is exactly the
confusion the removed filter caused.

## Amendment (2026-07-28, docs/adr/0054): `run.stop`, the one lock-blind Mutate

The registry (§1–2) gains one row: **`run.stop`** — a **Mutate**, argv
`stop --runid=<id>`, one closed client parameter (`runid`, validated as bare
ASCII alphanumerics so it can never become a flag, a path, or a second token).

It is a Mutate rather than a Spawn deliberately: it runs one short `ralphy stop`
and collects it, exactly as `sync push` does, and the process it starts writes a
file rather than driving a run.

**It is the one Mutate exempt from §6's run-lock awareness.** Every other write
verb refuses under a held `run.lock` because a run owns the tree while it works.
This verb exists precisely to act *while* a run holds the lock — guarding it
would make it refuse in the only situation it is for. `runlock.rs`'s refusal
message already said "wait for it to finish or **stop it**"; that sentence is now
literally actionable.

Everything else in §2 is unchanged, including the Spawn bullet's "keeps its own
lifecycle": a stopped run still ends itself. See
[ADR-0054](0054-cooperative-run-stop.md) for the mechanism and
[ADR-0032](0032-daemon-mode-supervised-launcher.md)'s amendment for why §6's
no-remote-kill exclusion survives.

## Amendment (2026-07-29): `plan.discard`, a Write whose target the verb fixes

The registry (§1–2) gains one row: **`plan.discard`** — a **Write**, in-daemon,
never a spawn, with **no client parameter at all** beyond the repo. It deletes
`.ralphy/plan.md` and nothing else.

### Why a named verb instead of `file.delete`

The Write amendment's denylist (`PROTECTED_DIRS` = `.git`, `.ralphy`) refuses
every generic byte-op that names `.ralphy`, and that refusal is correct: the
directory is daemon-and-run state the daemon itself reads back as trusted config.
So the capability could arrive one of two ways — a hole in the denylist, or a verb
whose target is not the client's to choose. This takes the second.

It is the same shape §1 already uses for `runs.list` ("no `path` input: the verb
alone fixes what is read") and for `board_argv`: **the table, never the client,
chooses what is touched.** A path in the payload is ignored rather than honoured,
and the integration test sends one to prove it. Nothing about `.ralphy` becomes
writable; one named artifact becomes discardable.

### Why the capability exists at all

A finalized plan is *picked up by the next run*: the planner writes
`<!-- ralphy-plan: issue=N -->` as the plan's last line, and
`ralphy_adapter_support::resume::plan_is_finalized_for` treats that as "do not
re-plan". That is the right behaviour for resuming an interrupted run, and it also
means an operator who changes their mind about a planned issue — most sharply when
the plan itself reports `## Feasible: no` — has a ready plan that will be executed
next. Until now the only way out was deleting the file by hand, outside the
ADE and outside every guard in it.

### What it does NOT gain

- **Not recursive, and not a follow.** Only a regular file is removed;
  `symlink_metadata` refuses a symlinked `plan.md` (which would unlink a file
  outside the repo) and a directory of that name. A path-less delete is exactly
  where a recursive one must never appear.
- **Not a plan writer.** There is no `plan.write`; the panel still *reads* the
  plan through `file.read`, like any other file.
- **Not run-lock-aware**, per the Write amendment's "Write does not consult the
  run lock". The browser gates the affordance while a run is live (a run owns the
  plan it is executing) and confirms through the design-system dialog first —
  which is where "any confirmation UX is the browser's job" already put it.
- **Absent is `NotFound`**, never a silent success: "there was no plan" and "the
  plan is gone" are different answers, and the panel says which.

## Amendment (2026-07-30): `project.remove`, a Mutate that spawns the existing subcommand

The registry (§1–2) gains one row: **`project.remove`** — a **Mutate**,
spawn-and-collect `ralphy daemon remove <slug>`, so the sidebar can drop a
project from the daemon's registry. No HTTP route is added: it rides the same
`/ws/command` envelope every other verb rides, and the argv is composed by
`dispatch::project_remove_argv` from a single `slug` param pinned to what
`ralphy_core::git::project_slug` can actually produce: `<owner>/<name>` for a
forge remote, or a SINGLE `path-<hash>` segment for a remoteless repo. Every
segment non-empty, every byte in `[A-Za-z0-9._-]`, no leading `-`, at most one
separator. An out-of-shape slug yields no argv and no spawn. Pinning the
two-segment form alone would have made every local-only project unremovable.

### Why a Mutate and not a Write

The Write amendment's division rule would have permitted a direct edit: the
registry is a daemon-owned file under the global store, not a repo path, so no
denylist stands in the way. It is still the wrong side of the line. `repos.toml`
has exactly **one owner today — the `daemon add` / `daemon remove` subcommand
pair** — which owns not just the bytes but the load→mutate→save sequence and
whatever invariants it grows. A second writer inside the daemon would make that
sequence a convention instead of a fact, and the two writers would drift the
first time either side gains a field. One owner beats a shorter code path.

That is also why the verb spawns rather than reimplements: `daemon remove` is
already idempotent (removing an unregistered slug prints "was not registered"
and exits 0), so the "already absent is harmless" acceptance falls out of the
existing subcommand rather than being re-established at the wire.

### Routing, and what is NOT deleted

The WS envelope routes on a registered `repo` before dispatch runs, so the
browser sends **both**: `repo` names the cwd the spawn runs in, `slug` names
what is unregistered. Those are normally the same project — which is fine, the
routing lookup precedes the removal — and the split is what keeps the existing
peer-proxy path working unchanged for a peer environment's project.

**The directory on disk is never touched.** The verb unregisters; it does not
delete, move, or clean anything under the project. The browser states that
literally in its confirmation, which is where "any confirmation UX is the
browser's job" already put it.

## Amendment (2026-09-15): `tree.find` and `tree.grep` — search is an Observe read

Two verbs join §2's **Observe** class: `tree.find { repo, query }` matches
entry *names* under the confined root, `tree.grep { repo, query }` matches
file *content*. Both answer `{ status, hits, truncated }` on the requesting
id; both are literal and case-insensitive; both run in-process on the daemon
that hosts the files (a peer's search runs on the peer, over the existing
relay) inside `blocking_read`, like `tree.list`. The division rule of §2
decides this without a new argument: a search reads OS bytes and needs no
repo judgment, so it is the daemon's, and §2's rejection of a per-gesture
`ralphy` spawn for tree navigation applies to a per-keystroke search with more
force, not less.

**The budget lives in the walker.** Nothing upstream of an Observe read caps
it — there is no timeout on the local path and only the relay's 60 s ceiling on
the peer path — so each search stops itself: 200 hits, five seconds, whichever
first, and says `truncated: true`. A query under two characters is answered
empty, never walked.

**`tree.grep` consults `.gitignore`; `tree.find` does not.** The 2026-07-26
amendment made the *tree* show ignored files because the operator must be able
to open `.ralphy/plan.md` or a build log by name, and `tree.find` keeps that
policy exactly — a name search must find what the tree can show. A *content*
search is a different act: walking `.venv/`, `node_modules/`-adjacent
vendoring, or `target/`'s siblings on every keystroke returns the noise the
operator did not write, at the cost of the files they did. So `tree.grep`
honours `.gitignore`, `.git/info/exclude` and the global excludes, keeps
dotfiles (only the gitignore filters are on, never the hidden-file rule), and
makes **one exception: `.ralphy/` is always searched** — the plan and the run
logs are what an operator is most often looking for mid-run, and every repo
ralphy touches ignores that directory. Binary and oversized files follow
`file.read`'s policy: a file the daemon would refuse to serve is not a hit.

**The result is the tree.** The ADE narrows the file tree to the hits
and their ancestors and shows nothing else — no results panel. A content hit
carries its occurrence count on the row, and opening one lands the editor on
the first occurrence with the find widget seeded, so the editor's own
next/previous walks the rest. §5 is not reopened: confinement and the login
remain the only two controls, and nothing becomes readable that was not.

**Rejected:**

- **A `ralphy grep` subcommand (Query class).** Bytes-only, no repo judgment;
  and the process cold-start per gesture that §2 already refused for tree
  expansion. If a second caller ever needs a confined search with this policy,
  the function the daemon calls is the one a subcommand would wrap.
- **Shelling out to `rg`.** A host dependency on Windows and on every WSL
  peer, for a walk the `ignore` crate already does in-process.
- **Regex, case, and "include ignored" toggles.** One operator, one answer —
  the argument that rejected the tree's own "show ignored files" toggle. A
  literal, case-insensitive search is the general case; each option returns
  only with a use that asks for it.
- **A results panel with excerpts.** The editor's find widget already walks a
  file's matches; a second list of the same matches is a second truth.
- **Search in the project box.** That field filters projects, and a field whose
  meaning depends on what is open is the confusion that sent an operator
  typing a file name into it (2026-09-10).

## Amendment (2026-09-15, ADR-0063): `worktree.list`, a Query

The registry (§1–2) gains one row: **`worktree.list`** — a **Query**,
spawn-and-collect `ralphy worktree list --format json`, so the branch picker
can show the ADE worktrees under `.ralphy/worktrees/` (ADR-0063 §2). The
argv is static (`dispatch::worktree_list_argv`): the verb takes no client input
beyond the `repo` slug every repo-scoped verb takes, so nothing remote can widen
the command line. The reply nests the CLI's `{ primary, worktrees: [{ name,
path, branch, base, dirty }] }` under the field **`checkouts`**, the way
`branch.list` nests under `branches`. A read: the subcommand never consults the
run lock.

**`worktree.add`** (2026-09-15, issue #405) — a **Mutate**, spawn-and-collect
`ralphy worktree add [--base=<ref>] -- <name>` (`dispatch::worktree_add_argv`):
the payload carries `name` (read as `branch_argv` reads it — empty yields no
argv) and an optional `base` (absent or `null` omits the flag; a non-empty
string becomes the single-token `--base=<ref>`, dash-safe like `label.set`'s
`--add=`; an empty or non-string `base` is a malformed request). The `--`
guard of `branch_argv` keeps the name positional, so a dash-led name reaches
the CLI and is refused there, never mis-parsed as a flag. Run-lock-aware in the
CLI (`guard_run_lock` against the primary tree, before the only write); a
refusal — held lock, invalid name, existing branch, branch checked out
elsewhere — relays as `{ status: "error", message }` with the CLI's stderr
verbatim, exactly as a refused `branch.create` does.

**`worktree.remove`** (2026-09-15, issue #409) — a **Mutate**, spawn-and-collect
`ralphy worktree remove -- <name>` (`dispatch::worktree_remove_argv`; `name`
read as `branch_argv` reads it). The CLI applies ADR-0063 §1's gates in
order — locked, dirty, `worktree remove` without `--force`, then `branch -d`
never `-D` — each a distinct one-line `Error:` the reply relays verbatim,
`branch kept: …` included (that one is an error whose directory IS gone and
whose branch is not, so a client re-reads `worktree.list` after every reply
rather than inferring from the status). The DAEMON refuses it first, before
composing any argv or spawning anything, while any live session's `checkout`
names that worktree: `{ status: "error", message: "worktree '<name>' has a
live console: close it first" }`. That gate runs on the daemon that owns the
session table — a peer-relayed remove is gated by the peer, on its own
`/api/peer/command`. Known limit: the run-lock guard is the PRIMARY's
`.ralphy/run.lock` (the daemon never launches a run in a worktree); a run the
operator started by hand inside the worktree is not seen, and its gitignored
`.ralphy/` does not dirty the tree.

**`checkout`** (2026-09-15, issue #406) — every repo-scoped verb accepts an
optional **`checkout: <name>`** beside `repo` (ADR-0063 §2). The daemon
resolves it WITHOUT a spawn — `checkout::from_payload` shape-gates the name
(one path component: no `/`, `\`, `.`, `..`) and then reads the pointer file
git writes for a linked worktree, `<root>/.ralphy/worktrees/<name>/.git` =
`gitdir: …`; a client never names a path, only a name the registered root
already holds. The Observe verbs that take a `path` — `tree.list`,
`file.read`, `file.image` — and the `/ws/tree` `watch`/`unwatch` PREFIX their
rel under the same root (`.ralphy/worktrees/<name>/<rel>`), and `tree.find` /
`tree.grep` walk from that prefixed dir: confinement (§5) and the watcher are
untouched — one root, one range check — and every reply stays in the
operator's coordinates (listing names, search hits relative to the worktree,
no path on a read; the `tree.dirty` push carries the operator's `path` plus
`checkout`). `runs.list` / `runs.watch` ignore it: a run takes the primary
tree (ADR-0063 §7). The Write verbs (`file.*`, `image.write`) REFUSE a
non-null `checkout` — `{ status: "error", reason: "refused", message: "writes
inside a worktree are not available yet" }` — because the `.ralphy` denylist
could never let the prefixed target through, and silently dropping the key
would land a Save from a worktree tab on the PRIMARY's file at the same rel;
lifting the denylist for `.ralphy/worktrees/<name>/` is a later slice. The
git-backed verbs (`changes.*`, `blob.read`, `branch.*`, `sync.*` —
`Verb::takes_checkout_cwd`, issue #407) run their composed `ralphy` command
with `.ralphy/worktrees/<name>` as `current_dir`: the argv is unchanged (no
prefixed `--path`), the verb acts on that worktree's index, working tree and
HEAD, and — because the worktree holds no `.ralphy/` — a worktree act is
neither held by nor holds the primary's run lock (by design: the run lock is
the primary tree's). The worktree dir is confined against the registered root
first, like a search's walk root: a symlink out of the repo is `unknown
checkout`. Under a selection the picker's "current" and the base of its
"+ new worktree from" row are the worktree's branch (`branch.list` runs
there). ADR-0063 §2 lists three families; `sync.*`
joins them here because its row lives in the Changes panel and a push of the
primary's branch under a chip naming a worktree is the collision that ADR
exists to remove. `config.*`, `board.list`, `issue.show`, `worktree.*`,
`label.set`, `run.stop` and `project.remove` keep the primary — `.ralphy/`
(config, queue, run lock, snapshots) is the primary's, and `worktree.*`
normalises to the primary itself. A name that fails the gate or has no
pointer file answers `{ status: "error", message: "unknown checkout" }` from
any Observe or git-backed verb (the git-backed ones answer it after the argv
composed and BEFORE any spawn; a Write refuses every non-null `checkout`
before resolving it, and the verbs that ignore the key never answer it) — the
one reply on which the shell drops its selection (ADR-0063 §4; ADR-0050's
`checkouts` amendment).
The searches resolve their walk root through `confine` against the registered
root before walking, so a worktree directory that is a symlink out of the repo
is refused exactly as `tree.list` refuses it. The watch socket applies the
shape gate only (no reply frame to refuse in; the `tree.list` of the same
level precedes every watch) and DROPS a frame whose `checkout` is present but
malformed — an empty string or a non-string never silently holds a primary
watch. (The amendment of 2026-11-01 below replaces the last two sentences:
every door now takes one confined value, the watch door included.)

## Amendment (2026-09-16): the registry self-heals on a gained remote

The registry key is the ADR-0008 D7 project identity — `owner/repo` from the
`origin` remote, or `path-<hash>` when there is none — derived when the repo
is registered and frozen there. The remote it was derived from is not frozen:
`/api/repos` reads it live on every request, which is how the sidebar's dot
turned "github" for a repo whose key still said `path-…` everywhere else
(Board, Spend, Runs, Settings, the desk records, the usage ledger). Worse, the
passive registration every `run`/`triage`/`init` performs upserted by slug
alone, so once the remote existed the next run inserted the forge key *beside*
the hash key: two sidebar rows for one directory, spend and desk split.

Three decisions:

1. **Registration is path-aware and migrates.** `ralphy daemon add` and the
   passive path share one registrar (`daemon/register.rs`): it looks the path
   up first, folds every entry already naming it into the winning key
   (`RegistryStore::rekey`), and carries the usage ledger
   (`ledger::rename_project`) and the events sink (`EventsStore::rekey`) with
   it. The rule is one-way — **a forge slug always wins; a hash never
   displaces a forge slug**: a remote that was removed keeps the forge key
   (the hash is not inserted, and `daemon add` says so), because regressing
   the key would strand the project's history behind a `git remote remove`
   typo. A renamed remote (`old/name` → `new/name`) migrates too. The
   registrar merges, not just moves — registries the old upsert already
   duplicated hold both keys for one path.

2. **The daemon triggers it, on the read that noticed it, and never
   interprets.** §3 holds: the slug a URL yields is `ralphy-core`'s call, and
   the daemon's only edit to `repos.toml` is still a spawned subcommand (the
   `project.remove` amendment). `/api/repos`, inside the blocking section that
   already reads `remote` per repo, hands every `path-*` entry that has an
   origin to `ralphy daemon add <path>` — synchronously — and re-reads the
   registry, so the first page that could see the remote already sees
   `owner/repo`; there is no stale render to reload away. Once per `(slug,
   remote)` for the router's lifetime (`rekey::HealMemo`): a remote whose URL
   yields no forge slug leaves the key a hash, and must not respawn the
   registrar on every page load. No heal at startup — `/api/repos` is the
   first thing every page load fetches, and a spawn inside `router()` would
   run inside every test that builds one.

3. *Replaced by ADR-0099 D4: the desk routes no longer read `former_slugs`.
   The daemon converts `desk.toml` once at start through the
   `former_slugs` an older release left, then drops them from `repos.toml`.*
   **The rename fact is persisted in the registry, and the desk routes read
   it.** `RepoEntry` gains `former_slugs` — written by the registrar, omitted
   when empty so an older store and a peer's parser keep their shape. `GET`
   and `PUT /api/desk` rewrite every record's `repo` and every `checkouts`
   key through that map (`rekey::rekey_desk`), read fresh from the registry
   like `/api/repos`. A daemon-lifetime memo of old→new was rejected: it
   misses a migration triggered from a terminal (`ralphy run`, the daemon
   uninvolved) and a daemon restart with a tab still open — in both a stale
   PUT would revert `desk.toml` for good, and with the hash entry gone nothing
   would re-heal it. Persisting the fact means any tab at any time is
   normalized and the desk converges on its first save; the CLI never writes
   `desk.toml` (one writer each: `repos.toml` the CLI, `desk.toml` the
   daemon).

The existing two-second blocking store observation also stamps the Git config
of hash-keyed registered roots. It resolves `.git` pointers and shared worktree
directories through `ralphy-git-read`, then reads metadata without spawning git.
A changed or newly readable config invalidates `repos` through the existing
`repos.dirty` push. The resulting `/api/repos` read remains the sole self-heal
trigger; the observer neither interprets remotes nor runs the registrar. Entries
leave this observation when their registry key is no longer a hash.

A live console keeps its stored launch identity, but session replies, console
attention requests and ownership comparisons follow the registry's persisted
aliases. Close, reattach, watch, takeover and the live-console worktree guard
accept the former and current project keys without replacing the session or
PTY. The registry remains the only owner of rename facts. Run history and
report identities are unchanged. Browser-side file tabs
(`wb.view.v1`) under the old slug close as `unknown repo` (#339 behaviour). A
*moved* remoteless repo still leaves an unreachable `path-*` orphan: its hash
is of the old path, so nothing can match it — out of scope.

## Amendment (2026-09-22): text has an encoding — Observe declares it, Write honours it

`file.read` (§2, Observe) serves "the working tree as OS bytes", and the one
text reader built decodes those bytes as UTF-8 or refuses them as `binary`
(`tree::text_of`: NUL in the first 8 KiB, or invalid UTF-8 anywhere). `file.write`
(the Write amendment) stores the JSON string's UTF-8 bytes. Both were written
for a repo whose text is UTF-8, and a Windows working tree is not that repo:
`Out-File` in Windows PowerShell 5 writes **UTF-16 LE with a BOM** by default,
`Set-Content` and most legacy tooling write the **ANSI code page**
(`windows-1252` in the Americas and Western Europe), and a `.md` with one `§`
in it opens as a tab that closes itself with a `binary` flash nobody sees —
while `tree.grep` skips the same file in silence. The refusal is enforced on
the right thing (bytes the daemon cannot faithfully round-trip) with the wrong
vocabulary (one encoding is the only text there is). This amendment is
**additive** to §2 and to the Write amendment; §5 is not reopened.

### 1. The daemon decodes; the class is unchanged

Observe still reads OS bytes and Write still writes them. What changes is the
*projection*: `file.read` answers a **Unicode string plus the encoding it was
decoded from**, and `file.write` **encodes the string back with the encoding
the client names**. The daemon never keeps state about it — the encoding rides
the wire both ways and the browser's tab is what remembers it. This is the
shape every editor that opens a working tree already has (VS Code's file
service decodes on read, re-encodes on save, and shows the encoding in the
status bar); Monaco itself sees only strings and does not enter into it.

### 2. Detection is deterministic; between code pages nobody guesses

`text_of` becomes a decoder with a fixed order:

1. A **BOM** decides: UTF-8, UTF-16 LE, UTF-16 BE. The BOM is stripped from the
   text and reported as a fact (`bom: true`), so a save puts it back.
2. **UTF-16 without a BOM** is recognised by the NUL pattern of the sniff
   window (NUL in every other byte, at even or odd offsets, with the non-NUL
   bytes ASCII-shaped). This is the only place a NUL is not the binary tell.
3. **Valid UTF-8** over the whole file is UTF-8 (the existing whole-file rule
   holds: a window check would false-positive on a split multibyte char).
4. Otherwise the bytes decode as the **fallback single-byte encoding**, which
   is a setting, never a guess: `files.encoding`, a per-repo key in
   `.ralphy/settings.json`, default `windows-1252`. A single-byte code page decodes any byte
   sequence, so the fallback never fails — which is exactly why statistical
   detection between code pages (`chardet` and kin) is rejected: it turns a
   wrong setting the operator can correct into a wrong guess per file that
   they cannot. VS Code ships `files.autoGuessEncoding` off for the same
   reason.
5. `binary` is what remains: a NUL in the sniff window that step 2 did not
   claim. `too large` and `not found` are untouched.

A client may name an encoding on the read (`encoding` param) to **reopen** a
file under a different one; steps 1–4 are skipped and the named decoder is
used. Encodings are the WHATWG labels (`utf-8`, `utf-16le`, `windows-1252`,
`iso-8859-15`, `shift_jis`, `gbk`, …) as `encoding_rs` implements them — the
Gecko decoder, the one set of names a browser and the daemon both already
know. No other crate is added and nothing is vendored to the browser.

### 3. Write is a round-trip or a refusal, never a substitution

`file.write` gains `encoding` (default `utf-8`, so every existing client keeps
its behaviour) and `bom`. The content is encoded with the named encoding and
the BOM is prepended when asked. **A character the encoding cannot represent
refuses the whole write** with a new reason, `unencodable`, carrying the
zero-based char index of the first offender; the daemon never emits `?` or a
replacement in its place. What the operator does with that — save as UTF-8,
delete the character — is the browser's dialog, not a daemon semantic
(the Write amendment's "any confirmation UX is the browser's job").
Confinement, the denylist and the run-lock stance of the Write amendment are
untouched: this changes which bytes are written, not where.

### 4. Search sees what the viewer sees

`tree.grep` (the 2026-09-15 amendment) shares `text_of` so a file the viewer
refuses is never a hit. That coupling is kept: the decoder replaces the
UTF-8 check there too, with the same fallback, so a `windows-1252` file is
searchable and its hits arrive as Unicode. A file that is `binary` after
step 5 stays invisible to search, as before.

### 5. The refusal stops closing the tab

The browser's response to `binary`, `too large` and now `unencodable` was a
2.6-second flash in the Runs panel and the tab closing under the click — the
mechanism was borrowed from run actions and was never visible from the
explorer. A refused *file* keeps its tab and shows the reason in the pane
where the content would be; only `not found` and a transport failure close
it, because there is nothing to hold a tab open for. The viewer's footer
gains an encoding pill (`UTF-8`, `UTF-16 LE`, `Windows-1252`) that is also
the "reopen with…" and "save with…" affordance.

### Rejected

- **`from_utf8_lossy` on read.** It opens the file at the cost of writing
  `EF BF BD` over every non-UTF-8 byte on the first save — a silent
  corruption in a viewer that edits. Worse than refusing.
- **Transcoding to UTF-8 on save without asking.** The operator owns the tree
  (the Write amendment); which encoding a file is in is a fact about their
  repo, not the daemon's to change on a save.
- **A `file.convert` verb.** Same reason: "this was cp1252 and not
  ISO-8859-15" is the operator's call, and once the encoding is a tab
  attribute, "save with…" already is the conversion, made deliberately.
- **Encoding as daemon state per path.** A tab that outlives a daemon restart,
  a file reopened from a peer, and two tabs on one file under different
  encodings all break it; the wire carrying it both ways has none of those.

### Consequences of the encoding amendment

- `tree::text_of` returns the text, its encoding and the BOM fact; `ReadError`
  is unchanged in shape and `binary` narrows to "NUL-bearing and not UTF-16".
  `WriteError` gains `Unencodable { char_index }`; the reason vocabulary
  gains the one literal `unencodable`.
- `file.read` answers `{content, encoding, bom}` and accepts `encoding`;
  `file.write` accepts `encoding` and `bom`. Both are optional on input with
  UTF-8 defaults — an older browser bundle against a newer daemon, or the
  reverse, keeps working for UTF-8 files.
- Fixtures for the detection order — UTF-8 with BOM, UTF-16 LE with and
  without BOM, UTF-16 BE with BOM, `windows-1252`, `shift_jis` under an
  explicit reopen, and a real binary — are byte literals seeded into a temp
  repo (`tests/file_encoding.rs`, `textcodec/tests.rs`), not files under
  `tests/fixtures/`: nothing in the repo's `.gitattributes` would keep a
  checked-in UTF-16 file safe from `autocrlf`. The round-trip test is the
  invariant: bytes in equal bytes out for every fixture, and `unencodable`
  fires with the right index.
- `files.encoding` is a per-repo key set through `ralphy config set` and
  the Settings panel, read by the daemon the way `session::spec` reads
  `.ralphy/settings.json` (a reparse, no core dependency — §3 holds). The
  daemon-wide default is the constant `windows-1252`; a persisted
  daemon-wide setting is deferred, since the daemon has no settings store
  and one key does not justify building it.
- Nothing here reaches the agents: they read the tree themselves, and the
  artefacts ralphy inlines into a prompt are its own UTF-8 files. The `.note`
  file ([ADR-0064](./0064-notes-on-the-stage.md)) has its own codec and never
  passes through `text_of`.
- [ADR-0049](./0049-workbench-serves-image-bytes.md)'s "`binary` now means
  binary and not an image we serve" narrows once more: binary, not an image,
  and not text in any encoding the decoder can name.

## Amendment (2026-09-27): the HEAD watch

The #310 amendment says "a tree change with no run and no manual refresh stays
invisible by design". One such change was too costly to leave invisible: a
branch switch made in a console. The branch chip and the Changes list kept the
old branch until the operator opened the Changes panel, and so did the sync
row.

The `/ws/tree` socket gets a **fourth subscription kind**, `head.watch { repo,
checkout? }`. It holds the checkout's gitdir and that gitdir's `logs/` dir
(`checkout::head_rels`). Both are ordinary §4 watches, without recursion. A
settled change pushes `head.dirty { repo, checkout? }`. The browser answers with
the same two reads that opening the Changes panel does: `changes.list` and
`sync.status`. Git rewrites `HEAD` on a checkout, and it appends to `logs/HEAD`
on every checkout, commit, reset and rebase. So one push covers a branch move
and a commit made outside the ADE.

What holds:

- **§3 holds.** The daemon watches file events. It never reads `HEAD` and never
  runs git. The gitdir comes from the `.git` pointer file, which the
  `checkout` resolver already reads. The branch name still comes from
  `sync.status`, which is a `ralphy` invocation.
- **Only the `HEAD` child passes.** The pump drops every other child of a HEAD
  rel. The filter is load-bearing: the push is answered with `git status`,
  which rewrites `index` in the same dir, and that write would push again
  without end. The filter is lexical (`watch::is_head_rel`). It accepts only
  the standard layouts, `.git` and `.git/worktrees/<name>` and their `logs/`.
  A gitdir anywhere else, or outside the watch root, gets no HEAD watch at
  all.
- **Local repos only.** A peer on an older build would hold the gitdir without
  the filter and loop. A peer repo is re-read when the tab becomes visible
  again.
- **No unwatch verb.** The browser sends `head.watch` on the tree's own socket.
  That socket is bound to one checkout and is closed when the checkout or the
  project changes. The teardown of §4 releases the hold.
- **Cost.** The cost is two more watched dirs per open project. The `.git` dir
  is busy, but the pump drops its events with a name comparison. Git runs only
  when HEAD really moved, and it runs the same two reads as one click on
  Changes.

## Amendment (2026-09-29): the host verbs, the first verbs with no repo

ADR-0067 says the ADE "starts the add, check and remove verbs through
the existing command transport". Every verb before these names a registered
repo, and `/ws/command` routes by that repo. A host has no repo: it is added
from the computer the browser is connected to, for that computer.

Seven verbs form the **host family** (`Verb::is_host`). Each one runs
`ralphy host …` on the daemon's own computer:

| Verb | Class | Reply |
| --- | --- | --- |
| `host.aliases` | Query | `aliases`: the hosts of the SSH config, resolved by `ssh -G` |
| `host.key` | Query | `key`: `known`, `unknown` with fingerprints, `unreachable`, or `proxied` |
| `host.trust` | Mutate | `{status:"ok"}` |
| `host.check`, `host.add`, `host.install`, `host.remove` | Spawn | `spawned`, `output`, `exited`, as for `run` |

What holds:

- **Local only.** `command_ws` serves a host verb right after `from_query`,
  before any repo routing. It is never relayed to a peer, and
  `/api/peer/command` refuses it. A host is always added from the computer
  that will reach it.
- **The child's own output is the progress.** The four Spawn verbs pass the
  hidden `--json` flag. The CLI then prints one JSON object per line
  (`connected`, `check`, `install`, `fixed`, `note`, `added`, `failed`).
  `host.install` was added by the ADR-0067 amendment of 2026-09-29 (#499). The daemon relays
  those lines as ordinary `output` chunks and does not read them. §8 still
  defers a structured run feed; this is not one. The browser splits the chunks
  into lines.
- **Free text is checked before `ssh` sees it.** These are the first verbs that
  carry free text. `dispatch::host_argv` refuses a destination or host that is
  empty, longer than 255 characters, starts with `-`, or holds whitespace or a
  control character. It also refuses a key path that is not absolute, a name
  that could be read as an option, a fingerprint that is not `SHA256:` and 43
  base64 characters, and a `rotate_token` that is not a boolean. A refusal is
  one `invalid host options` frame, and nothing spawns. A refused key path has
  its own failure, `host-key-file-not-full-path`. `ssh` still gets `--`
  before the destination.
- **The run lock does not apply.** No verb here touches a repo, so there is no
  run to wait for.
- **The teardown invariant is unchanged.** The streaming tail moved to
  `stream_child`, which `run` and the host verbs share. No arm kills the child.

## Amendment (2026-09-30): the registry verbs — add a project from the ADE

Until now a project entered the registry only from a shell: `ralphy daemon
add`, or the passive upsert of a first `init`/`run`/`triage`. The operator
works from the ADE and must be able to add a project there, on this
computer, on its WSL distro, or on a remote host (ADR-0067). Two verbs form
the **registry family**:

| Verb | Class | Payload | Reply |
| --- | --- | --- | --- |
| `dir.list` | Observe | `daemon`, `path` | `entries`, `more`, `start` |
| `project.add` | Mutate | `daemon`, `path`, `init` | `{status:"ok", slug, path}` |

### 1. Routing: a daemon target, not a repo

A project that is not registered has no repo to route by. Both verbs name a
**daemon** instead: `daemon` is a `daemon_id`, and no `daemon` means the
daemon the browser is connected to. `command_ws` serves them after
`from_query` and before repo routing, as it serves the host verbs.

The difference from the host verbs: **a registry verb is relayed to a peer**.
A path is a path on one filesystem, and each daemon owns its own registry
(ADR-0052). So the listing and the add run on the daemon that owns that
filesystem. `/api/peer/command` gains one branch for these two verbs. The peer
serves them against its own filesystem and its own registry. That branch
never routes again, so a relay loop stays impossible. `project.add` is a
Mutate, so the relay's refusal of Spawn verbs does not apply.

### 2. `project.add` spawns the existing subcommand

`repos.toml` keeps one owner: the `daemon add` / `daemon remove` pair (the
`project.remove` amendment). `project.add` spawns `ralphy daemon add [--init]
-- <path>` and collects its exit. The daemon never writes the file.

- `path` is free text. `dispatch` refuses a path that is empty, not absolute,
  longer than 4096 bytes, or holds a control character. A refusal is one
  error frame, and nothing spawns.
- `init` is a boolean. It adds `--init` only when the browser asked for it,
  after it showed "Create repository and add".
- The run lock does not apply. The project has no run yet.

`daemon add` gains three refusals. They apply to the CLI as well, because the
same defects exist there today:

- **A second clone of a registered slug.** The registry key is the slug, and
  the path is a mutable attribute of it. So adding `C:\Dev\ralphy-copy` would
  move the entry for `owner/ralphy` away from `C:\Dev\ralphy`. `daemon add`
  refuses when the slug is already registered at another path that still
  exists: "owner/repo is already added from \<path>". A registered path that no
  longer exists is still updated. That is the moved-repo case the registry
  already handles.
- **A path that does not exist, with `--init`.** `--init` never creates a
  directory. A typing error must not create a folder on the disk. §6 adds
  `--create`, which creates one folder when the operator asks for it.
- **A network path.** On Windows, a UNC path (`\server\share`) is refused.
  Reading it makes Windows authenticate over SMB to the named server, which
  sends the user's NTLM hash to that server.

### 3. `dir.list` is the one read outside a repo root

§5 confines every read to a registered repo root. `dir.list` is an exception,
and it has fixed limits:

- It lists **one level of directories**. It never recurses and never returns a
  file, a file's content, or a size.
- Each entry is a name and two bits: `repo` (a `.git` entry exists, file or
  directory, so a worktree counts) and `added` (the path is in this daemon's
  registry). Both bits come from reading bytes and from the daemon's own state.
  No `git` process runs, so §6 still holds.
- The prefix the operator typed is filtered in the daemon. At most 200 entries
  return, sorted without regard to case. `more` counts the rest.
- A dot directory, and on Windows a directory with the hidden or system
  attribute, is left out unless the typed prefix starts with `.`.
- Symlinks and junctions are followed. A directory the daemon cannot read is
  an entry-level error, not a failed command.
- A relative path is refused. `~` expands to the daemon user's home. On
  Windows an empty path lists the drives, and a UNC path is refused for the
  reason in §2.
- A call with no `path` returns `start`: the parent directory shared by most
  of this daemon's registered projects, or the home directory when there are
  none. It is computed from the registry each time. Nothing new is stored.

**Why this exception is acceptable.** §5 exists so that the file viewer is not
a reader of the whole disk. `dir.list` returns names of directories only. And
an authenticated operator can already open a console on the same daemon, which
is a full shell. The daemon has no read-only operator role. So `dir.list`
gives the operator no capability they do not already have. The control is the
same as in §5: who enters, by the ADR-0032 §4 login.

**This is not discovery.** CONTEXT.md says nothing scans the disk. That stays
true: `dir.list` reads one level, only when the operator asks, and it
registers nothing.

### 4. The WSL path on a Windows daemon

On a Windows daemon, a path under `\wsl.localhost\<distro>\` or
`\wsl$\<distro>\` names a directory of the WSL distro. Registering it on the
Windows daemon would run Windows `git` against the Linux filesystem, and the
agents would run in the wrong environment. The browser maps such a path to the
peer for that distro and rewrites it to the Linux path before it calls either
verb. When no such peer exists, the browser says so and does not call the
verb. The daemon refuses the UNC form in any case (§2, §3).

### 5. The reply also describes the listed folder (2026-10-01)

`entries` describe the children of the listed folder. The browser also needs
two facts about the folder itself. When the operator types a path that ends
with a separator, that folder is the one they chose. And when the chosen folder
is inside a repository, the button must name the repository root. So the reply
carries one more field:

- `dir`: `{path, root, added}`. `path` is the listed folder after `~`
  expansion. `root` is the nearest folder, the listed one or an ancestor, that
  holds a `.git` entry, or `null`. It is found by reading file metadata only,
  so no `git` process runs. `added` is true when `root`, or the listed folder
  when `root` is `null`, is in this daemon's registry.

One refinement of the hidden-folder rule in §3: an entry whose name is exactly
the typed prefix is kept, even when it is hidden. Without it, a hidden folder
typed by its full name (for example `AppData` on Windows) looks like a folder
that does not exist.

### 6. A missing folder, created on request (2026-10-02)

An operator who types a new folder name in the dialog wants a new project
there. §2 refused it, and the operator had to leave the ADE to create the
folder. The refusal stays the default; a new flag makes the folder when the
operator asks for it:

- `daemon add --init --create -- <path>` creates the last folder of `path`
  when it does not exist, then the repository. It never creates a parent: a
  missing parent is still "this folder does not exist", because a typing error
  is more likely there. `--create` without `--init` is refused, so a new folder
  always gets a repository.
- `project.add` takes `create`, a boolean. It is valid only with `init`.
- The browser asks for it only after it showed **Create folder and
  repository**, with the full path in the line under the field. It offers this
  only when the listed parent exists and is not inside a repository. Enter
  does not create a folder; only the click does. A name that ends with a space
  or a dot is refused, because Windows drops those characters and the folder
  would get another name.
- A peer that runs an older Ralphy does not know `--create`. Its refusal is
  shown as it is.

### Consequences of the registry verbs amendment

- The verb count grows from 49 to 51.
- The `dir.list` limits in §3 are the security boundary of this exception.
  Each limit has a test.
- The browser dialog, its states, and its focus behavior are UI decisions. They
  are recorded in the PRD, not here.

## Amendment (2026-09-30): the tree marks ignored entries

The 2026-07-26 amendment made the tree list ignored files. It did not let the
operator SEE which ones they are: an ignored `dist/` looked like a tracked
`src/`, and the only way to tell was to open `.gitignore`. Each `tree.list`
entry now carries **`ignored: bool`**. It is a mark, never a filter: the entry
is listed either way, and the rejected "show ignored files" toggle stays
rejected. The ADE draws a marked row faded, as VS Code does.

- **What counts as ignored.** Git's own sources and precedence: the
  `.gitignore` of each directory from the checkout root down to the listed
  one (the deepest one that matches decides, and `!pattern` counts), then
  `info/exclude`, then the global excludes. An entry inside an ignored
  directory is ignored, because git never looks inside one. The daemon still
  runs no git (§3): the rules are parsed in-process by the `ignore` crate,
  which `tree.grep` already uses.
- **Cost.** The one-level walk is unchanged. The mark reads rule FILES only,
  never a directory: a missing `.gitignore` fails fast, and once an ancestor
  is ignored, reading stops and every entry is marked without matching.
  Nothing is cached, so there is nothing to invalidate. The `tree.dirty`
  nudge of the directory that holds an edited `.gitignore` already re-lists
  it. The ADE then re-reads the levels it has open below that
  directory, and only when the re-listed level holds a `.gitignore`.
- **A checkout is listed from its own root.** A worktree lives under the
  primary's `.ralphy/`, which the primary ignores. Rules read from the
  primary would mark the whole worktree ignored. So `tree.list` with a
  `checkout` confines the worktree dir against the registered root, as the
  searches already do, and lists from there. A worktree reads the shared
  `info/exclude` through its `.git` file's `gitdir:` and `commondir`.
- **Known limit.** An edit to `info/exclude` or to the global excludes sends
  no nudge (`.git` is noise to the watcher), so it shows at the next re-list.
- **Wire.** The field is additive. An older peer sends no `ignored`, and its
  rows are drawn as before.

## Amendment (2026-09-30): rules recorded from the glossary

These rules were decided earlier and were recorded only in CONTEXT.md. On 2026-09-30 the glossary was cut back to definitions, so the rules move here without change. Nothing new is decided.

- **A CLI refusal is not an error frame.** A spawned command's frames are `output` (raw byte chunks, never line-aligned, so any "last line" fold must buffer across them), then exactly one terminal frame. A CLI refusal is `{"status":"exited","code":N}` after its complaint streamed as `output`, not an error frame, so a client that only watches the error branch never sees a refusal (#331).
- **Seed is not a fallback.** Since #300 the seed is reachable only under `file://` (`WBMode.seedAllowed()`), because a daemon-mode transport failure must surface as an error rather than be masked by fiction. The rule is checkable and pinned: **no seed inside `assets/ui/`**. A seed copy may drift from the thing it imitates; that is what makes it cheap.
- **Resume is not a retry.** Resuming the sockets is distinct from the fixed retry each subscription already does on a close it *heard*, and distinct from **waking** a peer daemon, which is about another machine.

## Amendment (2026-09-30): the browser client is not the one in Consequences

Consequences says the browser side is the `workbench:action` map plus a
"~40-line `wb-daemon.js`", both documented in `docs/WORKBENCH-BUILD-GUIDE.md`.
Neither is true now. Nothing new is decided.

- `wb-daemon.js` is 493 lines (measured 2026-09-30). It opens one
  `/ws/command` socket per command, one persistent `/ws/tree` socket per kind
  (tree, runs, changes), and one `/ws/session` socket per console. The file
  itself is the description of the client.
- The Runs panel is fed by the run snapshot (ADR-0047) through `runs.watch`
  and `runs.list`, not by `ralphy:run-event`. That event survives only as the
  demo control of the static `file://` page.
- `docs/WORKBENCH-BUILD-GUIDE.md` now holds only the `workbench:action` seam,
  the vendored-library procedures and the touch rules. It does not document
  the client.
- The socket description above (one `/ws/command` socket per command, one
  `/ws/tree` socket per kind, one `/ws/session` socket per console) is
  history since #740: the page holds one `/ws` socket and carries each of
  those on a channel of it (ADR-0082); #830 removed the three routes.

## Amendment (2026-10-15): a rename on a peer reaches the host

The 2026-09-16 amendment keeps the rename fact in one registry and lets the
desk routes read it. It did not say what happens when the registry is a
peer's. Seen live: a project on a WSL peer gained an `origin`, the peer
re-keyed it from `path-<hash>` to `owner/repo`, and the host kept the old key
in two places. The host's desk record still named `<peer>/path-<hash>`, so the
window had no project and its console stayed blank. The host's tree poller
kept asking the peer for the old key, and the peer answered `unknown repo`
every 1.5 s, with one log line each time, until the tab closed.

Three decisions. *All three, and the paragraph after them, are replaced by
ADR-0099 D4 to D6: a repo id never changes, so no lookup follows a former
key, `/api/repos` serves no `former_slugs`, and a peer of protocol version 5
or older shows as degraded.*

1. **A peer resolves a former slug.** Every lookup that serves a request from
   a repo key — the peer routes, `/ws/command`, `/ws/tree` and `/ws/session` —
   accepts a key the registry has since re-keyed (`former_slugs`) as the key
   it lives under. An exact key always wins. `RegistryStore::entry` stays
   exact: the registrar and the audit read use it to ask "is this key
   registered", and a former slug is not.

2. **A peer serves its rename facts.** `/api/repos` rows gain `former_slugs`,
   omitted when empty. The field is additive, so `PEER_PROTOCOL_VERSION` does
   not change: a host that does not know the field ignores it, and a peer that
   does not send it folds as "no renames".

3. **The host maps a peer's rename in the desk.** The desk routes add
   `<peer>/<old>` → `<peer>/<new>` for every peer row to the map they already
   build from the local registry, and `rekey::rekey_desk` is unchanged. The
   rows come from the cache that `/api/fleet` fills, so a peer that is down
   still maps from its last-known rows. A cold cache maps nothing, which is
   the behaviour before this amendment.

Session and console attention reads use the same local and cached peer alias
map as the desk. Peer rows are normalized after their daemon prefix is added;
locally hosted free consoles that refer to a peer project use that peer's
aliases too. A cold peer cache keeps the previous key until fleet rows are
read. An exact registered key wins over any former slug. A numeric session id
alone never overrides the daemon and project ownership of a supplied key.

## Amendment (2026-10-15): `file.stat` and `tree.size` — the properties of a file or a folder are an Observe read

Two verbs join §2's **Observe** class. The ADE uses them for the
Properties dialog of the file tree. Both read OS bytes and need no repo
judgment, so the daemon answers them in-process inside `blocking_read`, like
`tree.list`. A peer answers them on the peer, over the existing relay.

- **`file.stat { repo, path, checkout? }`** answers one path, at once:
  `{ status: "ok", name, kind: "file" | "folder", size?, modified, readonly,
  ignored, type? }`. `size` is the logical length in bytes and is sent for a
  file only. `modified` is milliseconds since the Unix epoch. `type` is sent
  for a file only: `{ class: "text" | "image" | "binary" | "too_large",
  encoding?, bom?, image? }`. The class is not decided here. It is the result
  of `tree::read_with` and `tree::read_image`, so the dialog can never call a
  file text that `file.read` then refuses. A path that is missing or outside
  the root answers `{ status: "error", reason: "not found" }`, as every
  Observe read does.
- **`tree.size { repo, path, checkout? }`** walks one folder and answers
  `{ status: "ok", bytes, files, dirs, ignored_bytes, truncated }`. It counts
  what is on the disk, including `.git`, `node_modules` and `target`:
  `HARD_EXCLUDE` is a rule of the listing, not of a size. A symlink counts as
  one item with the size of the link and is never followed, so the walk cannot
  leave the root. `ignored_bytes` is the part of `bytes` that git ignores,
  by the rules of the 2026-09-30 amendment (an ignored folder ignores
  everything below it).

Both take the optional `checkout` of ADR-0058 and read from the checkout's own
root, as `tree.list` does. The ignore rules anchor there: the primary ignores
`.ralphy/`, where the worktree lives, so rules read from the primary would mark
every file of the worktree as ignored.

**The budget lives in the walker.** As for `tree.find` and `tree.grep`, nothing
upstream caps an Observe read. So `tree.size` stops itself after 200,000
entries or five seconds, whichever comes first, and says `truncated: true`.
The numbers it has are then a lower bound. The relay ceiling for a peer is
60 s, so the budget fits inside it.

**One walk at a time.** The daemon holds one slot for `tree.size`. A second
request while the slot is taken answers `{ status: "error", reason: "busy" }`
at once. Four threads for five seconds is the most that a forgotten click can
cost, and the slot keeps clicks from adding up.

**There is no cancel verb.** A read is one request and one reply, and a
blocking task cannot be cancelled. Closing the dialog drops the reply on the
page, and the walk ends by its budget. A real cancel needs a control channel
that no Observe verb has, and a peer would have to understand it too. The gain
is a few seconds of CPU, so it is not built.

**The engine is the `ignore` crate, already a dependency.** The walk is
`ignore::WalkBuilder::build_parallel` with four threads, every filter off, and
no link followed. Four is a cap that leaves CPU for the consoles that the same
daemon serves.

Measured on 2026-10-15 with a throwaway Rust program (rustc 1.98.0, `ignore`
0.4.33, median of five runs, warm cache; the same count of files and bytes
from all three engines):

| Tree | Entries | `read_dir` stack | `ignore` x4 | `ignore` x8 |
| --- | --- | --- | --- | --- |
| Windows 11, 12 CPUs, `C:\Dev\ralphy` with `target/` | 315,000 | 1,369 ms | 474 ms | 342 ms |
| WSL 2 ext4, 4 CPUs, a `target/` tree | 13,800 | 44.8 ms | 17.1 ms | 16.5 ms |
| WSL 2 ext4, `~/.cargo` | 23,000 | 82.6 ms | 34.3 ms | 33.5 ms |
| WSL 2 ext4, `~/go` | 19,500 | 74.5 ms | 26.8 ms | 28.5 ms |
| Windows, `daemon/src` | 219 | 3.3 ms | 4.4 ms | 4.2 ms |
| WSL 2 drvfs (`/mnt/c`), `daemon/src` | 219 | 287 ms | 94 ms | 65 ms |

The parallel walk is 2.4 to 4.4 times faster on every large tree. It is about
one millisecond slower on a tiny tree, which is the cost to start the
threads. The first run of the sequential walk on the Windows tree, with a cold
cache, took 9.0 s. The drvfs costs about one millisecond per entry, so a large
folder there ends by the budget. On four CPUs, eight threads add nothing.

**Peers.** The two verbs are new. An older peer answers
`{ status: "error", message: "unknown verb" }`, which the page already shows as
a refusal, and the dialog says that the host runs an older daemon. So the
reply shapes of version 4 do not change for a peer that does not know the
verbs (see the amendment of ADR-0052 of 2026-10-10), and
`PEER_PROTOCOL_VERSION` stays 4.

**Rejected:**

- **A sequential `read_dir` walk.** It is slower by 2.4 to 4.4 times on a
  large tree, and the `ignore` walker needs no new dependency.
- **`jwalk` or `dua-core`.** `jwalk` is archived by its owner (2026-08-05) and
  was the slowest in the measures we found. `dua-core` is fast but is a new
  dependency with code for each system, for one dialog.
- **Size on disk.** On Windows it costs one more system call for each file
  (`GetCompressedFileSizeW`) and loses part of the gain above. On Unix it
  needs a rule for hard links. The question "how big is this?" is answered by
  the logical size. A row for the size on disk can be added later for a file.
- **A classification of the first 8 KiB for `type`.** It is a second rule for
  "what is text", and the dialog could say text for a file that the ADE
  then refuses to open.
- **Hiding `.git`, `node_modules` and `target` from the size.** The number
  would differ from the one every other program shows.

### Consequences of the file.stat amendment

- The verb count grows from 51 to 53.
- The ADE shows the facts when the Properties dialog opens, and reads
  them again each time it opens (ARCHITECTURE §7, the row for the size and
  the kind of a file or a folder).
- A `tree.size` of a large folder on a peer can take the whole budget. The
  dialog shows the numbers it has with a "stopped after 5 s" note.

## Amendment (2026-10-19): `file.upload` — a file from the operator's computer is a Write in parts

The operator drops files from their computer on a folder of the file tree,
or picks them with "Upload…" in the menu of a folder. One verb joins the
**Write** class. It writes OS bytes inside the confined root and needs no
repo judgment, so the daemon answers it in-process, like `file.write`. A
peer answers it on the peer, over the existing relay.

### The verb

**`file.upload { repo, path, id, offset, total, data, on_conflict? }`** sends
one part of one file. `path` is the target, relative to the root. `id` is a
random name the page gives to one upload (`[0-9a-f]{32}`). `data` is the
base64 of at most 1 MiB of the file, starting at byte `offset`. `total` is
the size of the whole file. The page reads each part from the `File` with
`File.slice()`, so it never holds the whole file in memory.

- The daemon appends a part to `.ralphy/uploads/<id>.part` only when the
  length of that file equals `offset`. Otherwise it answers
  `{ status: "error", reason: "offset", expected }`, and the page sends again
  from `expected`. This is how an upload continues after a failed request.
- `total` above the limit (below) is refused at the first part, with
  `reason: "too large"`. The daemon also refuses a part that would write
  past `total`.
- The part that ends the file (`offset` + its length = `total`) also carries
  `on_conflict`: `"fail"` (the default), `"replace"` or `"keep_both"`. The
  daemon then moves the `.part` file to `path` with one rename. Before that,
  the target is checked by `fswrite` like every Write: confined, and never
  inside `.git` or `.ralphy`. With `"fail"`, an existing target answers
  `reason: "conflict"`. With `"keep_both"`, the daemon chooses the first free
  name of the form `name (1).ext`, `name (2).ext`, …. The reply to the last
  part is `{ status: "ok", path }`, with the path the daemon used.
- A write under a `checkout` is refused, as for every Write today.

The `.part` file is in `.ralphy/`, so the tree, the watcher and git never
see a half-written file. It is on the same disk as the target, so the last
rename is atomic. When an upload starts (`offset` 0), the daemon deletes
each `.part` file in `.ralphy/uploads/` older than one hour. A closed page
leaves no file behind for longer than that, and the daemon needs no timer.

### The limit

`files.upload_max_mb` in the repo settings, next to `files.encoding`, sets
the largest file. The default is 25. A value above 1024 is read as 1024,
and the daemon logs a warning, as it does for an unknown encoding. The
limit is read where the daemon checks it, at the first part. Each request
still fits under `MAX_COMMAND_BYTES`, so the transport cap does not change
(ADR-0072 D11).

### Any kind of file

The daemon does not check the kind of the file. The operator can already
create any file through the tree and the console, so a list of allowed
kinds would protect nothing and would refuse files the operator needs. The
daemon only writes the bytes: it never runs, opens or unpacks them. A zip
file stays a zip file.

### Audit

Only the last part writes an audit record: the target path, the size, and
the result (created, replaced or conflict). The other parts and an upload
that never ends write none. The record shows what entered the tree.

### The page

- The tree accepts the drop through the `dnd` extension that Wunderbaum
  already has (`dnd.dragEnter`, `dnd.drop`, `dataTransfer.files`). The page
  does not turn on `dragStart`, so nodes of the tree cannot be dragged. A
  drop on a file means its folder. A dropped folder is refused with a
  message.
- One dialog per drop lists the files, refuses each file over the limit,
  and asks once for all names that already exist: replace, keep both, or
  skip.
- One store sends the files one after another, one part at a time. A card
  at the bottom of the files panel shows the progress and has a button to
  cancel. A change of project does not stop an upload. When the request
  fails, the card offers to try again from the confirmed offset.

**Peers.** The verb is new. An older peer answers `unknown verb`, and the
card says that the host runs an older daemon. `PEER_PROTOCOL_VERSION` does
not change.

**Rejected:**

- **One request with the whole file.** A request is capped near 5.4 MiB,
  and a raise of that cap would apply to every command and to the peer
  route.
- **A new HTTP route that streams the body.** Safari does not send a request
  body as a stream, the route would need its own cap, and the page could not
  show the progress of each part with `fetch`.
- **Parts sent in parallel.** Over one tunnel they are not faster, and the
  daemon would have to put parts back in order.
- **A list of allowed kinds of file.** See "Any kind of file" above.

### Consequences of the file.upload amendment

- The verb count grows from 53 to 54.
- `.ralphy/uploads/` is a new folder that the daemon owns, like
  `.ralphy/clipboard/`.

## Amendment (2026-11-01, issue #842): a checkout gives only a confined root

This amends the `checkout` part of the `worktree.list` amendment
(2026-09-15).

- **One value.** `Checkout::confine` confines
  `<root>/.ralphy/worktrees/<name>` against the registered root (§5) and
  returns a `ConfinedCheckout`. It is the only way from a checkout name to
  a directory: `Checkout` has no public directory method. Every door that
  uses the folder takes this value: the Observe verbs, the `current_dir` of
  the git-backed verbs, `note.write`, the console launch, the `/ws/tree`
  `watch` and `head.watch`, and the read of the HEAD pointer
  (`checkout::head_rels`). A folder that leaves the root (a symlink out of
  the repo) is `unknown checkout` from every verb, the reads included.
- **Two strategies, one per use.** `ConfinedCheckout::cwd` is the lexical
  path, for the `current_dir` of a child: the canonical form on Windows
  starts with `\\?\`, and a child program may not accept that.
  `ConfinedCheckout::root` is the canonical path, for a walk, a write root
  and the pointer read: confinement compares canonical paths. A read that
  confines against the primary root keeps the prefixed `rel`.
- **The watch door confines.** `/ws/tree` still applies the shape gate and
  drops a malformed frame. For a local watch it then resolves the name
  against the pointer file and confines the folder. A refusal holds no
  watch and writes one log line. The socket has no refusal frame; the
  `tree.list` of the same level answers `unknown checkout` first.
- **Every watch path is resolved.** The watch registry
  (`WatcherManager::watch`) refuses a `..` by its text, then resolves the path
  with `confine` against the root it watches. So a plain watch path with no
  `checkout` key, a path inside a confined checkout, and a peer's watch
  subscription (`/api/peer/tree/poll`, which arms through the same registry)
  hold no OS watch on a folder that links out of the root. The peer skips such
  a path like a missing one.

**Rejected:**

- **Keep the directory method public, with a doc comment.** A caller can
  still skip the confinement. That is how two doors missed it before
  (`cfba9d8b`, `a494cab3`).
- **A refusal frame on the watch socket.** The socket has none, and the
  listing that comes before every watch already tells the client.

## Amendment (2026-11-15): `file.preview`, the token of an HTML file with scripts

By [ADR-0089](./0089-an-html-file-runs-its-scripts-only-when-the-operator-allows-it.md).

| Verb | Class | Payload | Reply |
| --- | --- | --- | --- |
| `file.preview` | Native | `repo`, `checkout` | `{status:"ok", token}` |
| `file.preview` | Native | `repo`, `revoke` | `{status:"ok"}` |

It is the first verb of the `Native` class: the daemon answers it from its
own memory, with no child and no read of the repository. The token opens
`GET /preview/<token>/<path>` for the files of the checkout, and `revoke`
ends it. The verb is never relayed: for a project of a peer the token is
made here, and the route reads the files from the peer (ADR-0089, amendment
of 2026-11-23).

## Amendment (2026-12-22): an upload may place a file in `.ralphy`

This amends the `file.upload` amendment (2026-10-19).

- The target of `file.upload` may be inside `.ralphy`. The operator keeps
  files of their own there, such as notes and documents for an agent, and
  `.ralphy` is ignored by git in every repo Ralphy touches. An upload
  still refuses a target inside `.git`, under every spelling the OS treats
  as equal, and the vault's file name.
- The other Write verbs keep the denylist of `.git` and `.ralphy`.
  `fswrite::confine_upload_target` is the check of an upload target, and
  `fswrite::confine_outside_protected` stays the check of every other
  byte-op.
- An upload may replace a file the daemon reads back, such as
  `.ralphy/settings.json`. The page already changes the keys of that file
  through `config.set`; an upload can also write a key that `config.set`
  refuses. The operator is the one writer of the tree and accepted this on
  2026-12-22.
- The page offers "Upload…" and accepts a drop on every folder except a
  folder in `.git`.

## Amendment (2026-12-29): `host.update`, a host verb whose job the daemon keeps

ADR-0067, amendment of 2026-12-29, adds the update of hosts. It uses the host
verbs of the amendment of 2026-09-29, with two differences.

| Verb | Effect class | Reply |
| --- | --- | --- |
| `host.update` | Spawn | `spawned`, with the id of the **update job**; its payload is one host or the whole list |
| `host.update.stop` | Mutate | one reply; the job ends after the host in progress |

- **The daemon reads the JSON lines of the child.** For the other host verbs it
  relays them and does not read them. Here it keeps the phase and the result of
  each host in the job, because the job must continue with no page.
- **The state is a read.** `GET /api/updates` gives the job, and an
  `updates.dirty` push on `/ws` says that it changed. The child is still
  `ralphy host update`, and the daemon still makes no SSH connection for it.
- **The answer uses the same two verbs.** A job waits with the question of a
  host. `host.update` with the id of the job in `agree` says yes, and
  `host.update.stop` says no. Each request gets one reply, also over
  `POST /api/command`, because the page reads the job and not the child.
- **Only an operator session may start or stop it.** A bearer token is refused,
  as for the update of this computer (ADR-0056 §11). The same is true for every
  other host verb: each one can change another computer, and no command of the
  CLI uses them with a token.
- **Local only**, as every host verb: a peer never receives it.
- **Update all is one flag.** With `all`, the payload can name more than one
  host in `hosts`, and `this` adds this computer. The operator agreed to the
  list, so a host with a question is skipped.
- When the job includes this computer, the daemon starts the hand-over of
  ADR-0056 §13 itself.
