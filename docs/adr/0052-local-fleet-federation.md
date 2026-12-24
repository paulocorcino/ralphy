# Local fleet federation: two daemons, one ADE

Status: accepted — **validated live** against a real WSL peer (issue #353); see
[0052-local-fleet-validation.md](0052-local-fleet-validation.md) for the verdict
per phase, the five amendments below, and the host issues kept separate from
them.

Amended by ADR-0109 (proposed): §1, a WSL daemon also reads the path of the Ralphy binary for Windows from the Windows store and runs that binary to protect its store key; §3, the descriptor and its token stay owner-only for now.

A Windows operator with projects inside WSL cannot see them. The daemon lists
the repos of the environment it runs in, and a WSL repo belongs to a different
environment — a different filesystem, a different toolchain, a different vendor
CLI inventory.

The instinctive fix is to let the Windows daemon reach across the boundary and
read `\\wsl$`. [ADR-0032](0032-daemon-mode-supervised-launcher.md) §3 already
rejected that — "one daemon per environment; WSL is just Linux", no `\\wsl$`
registry reads, no `wsl.exe` spawn recipes — and
[CONTEXT.md](../../CONTEXT.md) already says a session is spawned native to the
hosting daemon's OS, "picking a WSL repo means picking the WSL daemon, never a
cross-boundary spawn".

So the architecture was never the gap. The gap is that **nothing federates the
two daemons**. ADR-0032 answers this with the **control plane** (Phase 2,
outbound tunnel, enrollment), and the **fleet** vocabulary in CONTEXT.md already
names "a Windows host and its WSL distro" as two members of one machine — but
no line of that exists in code, and an operator should not need a hosted control
plane to see the repo sitting on the other side of their own laptop.

This ADR defines **local fleet federation**: the same fleet shape, between
daemons on one machine, with no control plane, no inbound port, and no human
step.

## Grounding

Every decision below rests on measurements taken on a Windows 11 host with
WSL2 Ubuntu-22.04 in default NAT mode. They are recorded because several of
them contradict the intuitive design.

| Measurement | Result |
| --- | --- |
| Windows → WSL listener bound to `127.0.0.1` | **HTTP 200** (WSL2 `localhostForwarding`) |
| WSL → Windows listener bound to `127.0.0.1` | fails (separate netns) |
| WSL → Windows listener bound to `0.0.0.0`, via gateway | HTTP 200 |
| `git rev-parse` on a repo over `\\wsl.localhost` | **fails** — `detected dubious ownership` |
| Recursive walk of a 103,596-file repo over `\\wsl.localhost` | **aborted at >120 s** |
| Single directory listing over `\\wsl.localhost` vs native | 58 ms vs 15 ms |
| `git status` native inside WSL, same repo | **22 ms** |
| `wsl.exe -e true` warm | 163 ms |
| Write to `/mnt/c/Users/<user>/.ralphy/` from WSL | works, 7 ms |
| `chmod 600` on `/mnt/c` | **silently ignored** — 9p drvfs without `metadata` |

## Decision

### 1. Nothing crosses the filesystem boundary

No daemon reads or writes another environment's repo. This restates ADR-0032
§3, but the measurements above turn it from a preference into a constraint:
git **refuses to operate** on a WSL repo reached over UNC, and the ADE's
tree walk does not complete. A cross-boundary daemon would not be a slower
ADE; it would be a broken one.

Two further breakages make the point structural rather than a matter of
tuning. With `rev-parse --show-toplevel` failing,
[`project_slug`](../../crates/ralphy-core/src/git.rs) falls back to hashing the
path string, so the same repo registers under two identities depending on which
side observed it. And the vendors' session stores are keyed by a mangled cwd
(Claude) or a lowercased Windows path (Gemini), so token attribution would
split too.

The **only** thing that crosses the filesystem boundary is the peer descriptor
of §3 — one small file, written once per daemon boot.

### 2. Transport: the local daemon dials the peer over loopback

The daemon that serves the browser is the **local** daemon; every other
enrolled daemon on the machine is a **peer**. The local daemon opens the
connection; the peer never dials in.

Both daemons stay bound to `127.0.0.1`. This is possible only because WSL2's
`localhostForwarding` relays a Windows-side `127.0.0.1:<port>` connection into a
WSL listener bound to `127.0.0.1` — measured, and the reason this ADR does not
need the outbound tunnel Phase 2 requires.

The consequence is the load-bearing one: **neither daemon ever leaves
loopback**, so both keep `AuthPolicy::Localhost`, no firewall rule is added, no
LAN interface is exposed, and the operator's credential experience is unchanged.

The federated request is server-side. A browser page served by the local daemon
cannot call a peer directly: the origin check matches the daemon's own bound
**port** and the daemon emits no CORS header at all, so a cross-port fetch is
refused and would be discarded by the browser even if it were not. The local
daemon therefore proxies, and the browser only ever speaks to one origin.

This introduces the first HTTP client into `ralphy-daemon`, which today has
none. That is a real cost, accepted deliberately: it is one dependency, at one
seam, replacing the alternative of a second listener and a second origin.

### 3. Discovery and handshake: one descriptor file, one token per daemon

Nothing on disk records a daemon's live port today — not `daemon.toml`, not any
pid file — and autostart does not pass `--port` through. Federation needs that
fact to exist, and it needs a credential. Both are the same file.

On boot, a daemon that was started with a peer target writes a **peer
descriptor** into that peer's store (from WSL, `/mnt/c/Users/<user>/.ralphy/`;
measured writable at 7 ms), carrying:

- `daemon_id`, `name`, `avatar` — the ADR-0032 identity triple;
- `port` and the loopback address to dial;
- the environment label (distro name, OS);
- the **access token of the announcing daemon**;
- the **protocol version** it speaks.

The handshake is then trivial: the local daemon reads the descriptor and dials
with `Authorization: Bearer <token>`, which the daemon already accepts under
both `Bearer` and `Session` policies with a constant-time compare. No new
cryptography, no enrollment code, no human step.

**Each daemon keeps its own token.** ADR-0032 requires a per-daemon revocable
credential — "revoking one daemon never shuts the fleet" — so a single secret
shared by both is refused: revoking it would revoke both.

The protocol version is carried for a reason the topology forces: two daemons
on one machine are upgraded independently, and a Windows daemon newer than its
WSL peer must fail with a legible message rather than a decoding error. The
version is checked on connect and a mismatch marks the peer degraded, not
silently partial.

**What the token does and does not protect.** It protects against other users
and other machines. It does **not** protect against malicious code running as
the operator, which can simply read the descriptor — and on `/mnt/c` it cannot
even be mode-protected, because that mount is 9p drvfs without `metadata` and
`chmod 600` is silently ignored, leaving only the Windows profile ACL. This is
not a regression: it is the trust boundary the daemon already operates under,
where the `Localhost` policy authorizes everything on loopback with no
credential at all. It is recorded so no one describes this mechanism as
protection it does not provide.

### 4. Liveness: nudge, never supervise

A WSL daemon dies in ways a Windows one does not. The VM idle-terminates
(`vmIdleTimeout`), and `systemd --user` does not survive the last session
without `loginctl enable-linger`. A descriptor therefore outlives its listener:
the port is announced, the daemon is gone.

So a descriptor is a **claim, not a fact**. The local daemon probes the peer and
reports it as unreachable exactly the way the registry already reports an
unreachable repo — entries are never auto-deleted, only marked.

When a peer is unreachable, the local daemon may **nudge** it: a
fire-and-forget `wsl.exe -d <distro> -e …` that asks the distro's own systemd to
start the unit, measured at 163 ms warm. The daemon does not hold the `wsl.exe`
process, does not parent the daemon through it, and does not signal it.

This is the distinction that keeps §4 inside ADR-0032 rather than against it.
What ADR-0032 rejects is *supervising* work across the boundary — "opaque
process trees, signal quirks". What it already blesses is a wake nudge (the
documented `schtasks` task that wakes the distro at logon). Starting a peer is
the second kind: supervision belongs to systemd **inside** the distro, never to
a Windows parent.

`loginctl enable-linger` is therefore a documented prerequisite, not an
implementation detail — without it the unit cannot outlive the session that
started it, and no nudge can fix that.

### 5. Identity: the aggregate key is `daemon_id` + slug

The registry is a `BTreeMap<slug, RepoEntry>`, and a slug is not unique across a
machine. This is measured, not hypothetical: `paulocorcino/FinCal` is registered
on **both** sides of this very host — `C:/Dev/FinCal` on Windows and
`/home/corcino/FinCal-273` in WSL. A naive merge silently discards one.

The federated view is therefore keyed by `(daemon_id, slug)`. The per-daemon
store keeps its own shape — a daemon's `repos.toml` is unchanged, and each
daemon remains authoritative for its own repos. Only the aggregate is composite.

This propagates: `desk.toml` records reference a repo by slug
([ADR-0050](0050-desk-layout-is-daemon-state.md)), and a desk that spans two
environments must disambiguate the same way.

### 6. Capability: the roster reports presence, per daemon

The roster is capability-blind by design — it reports what the daemon *can
launch*, "never whether the vendor CLI is installed or authenticated on the
host". Federation makes that blindness misleading rather than merely
incomplete: the vendor inventory genuinely differs per environment, so a global
agent list offers agents that cannot run where the repo lives.

The roster gains an **availability** field, computed by each daemon for its own
environment via `ralphy_proc_util::locate_program` — already the single source
of truth for "is this program available, and where", and already a dependency of
`ralphy-daemon`. No new crate, no new probe, no adapter-trait method. The
ADE's agent row already carries `disabled` and a `title`, so the UI
insertion point exists.

Because each daemon computes its own, federated availability is correct with no
cross-boundary probing at all.

**Presence, not login.** Probing a vendor login requires the vendor crates,
which the daemon must not link (ADR-0032 §10), and
[ADR-0013](0013-run-auth-preflight.md) already settled that the run preflight is
presence-only. Login validation stays where it lives: `ralphy init`, run inside
the environment it is validating.

Availability is deliberately a *signal*, not a gate: the existing "CLI not
found" errors remain the backstop. The signal exists because presence and
usability diverge here in a way an operator cannot see. On this host `opencode`
runs from WSL (1.18.4) — but resolves to `/mnt/c/…`, a Windows binary reached
through interop, which `locate_program` refuses on purpose (ADR-0043 D16), since
a Linux daemon must not spawn a Windows binary against a Linux cwd. Without the
signal, the operator sees "installed" and the daemon says "not found".

### 7. What crosses, and what never does

| Surface | Where it runs |
| --- | --- |
| File tree, file read, image bytes, file write | the **owning** daemon |
| git, Changes, stage/commit/discard/sync/push | the **owning** daemon |
| Run and queue dispatch, run snapshots, watch | the **owning** daemon |
| Agent ADE sessions | the **owning** daemon, always |
| Aggregated repo list, desk, UI assets | the **local** daemon |
| Free console | the **local** daemon (see below) |

A **free console** may be hosted by the local daemon with `wsl.exe -d <distro>
--cd <path>` as the PTY program. The scrollback ring and reattach then stay on
one side, which is a real reduction in proxy work, and a free console is by
definition an unmanaged shell — nothing about a run depends on it.

An **agent session** may not. It needs the environment's toolchain and the
repo's `.ralphy` artifacts, CONTEXT.md requires it to be native to the hosting
daemon's OS, its events would carry the wrong daemon's identity, and resize and
Ctrl+C through `wsl.exe` are precisely the signal quirks ADR-0032 names.

`verify.command` remains denied at the remote boundary. Federation does not
widen it — a proxied request is still a remote request, and it becomes `argv[0]`
of a child spawned in the repo root either way.

## Rejected alternatives

- **Read WSL repos over `\\wsl$` / `\\wsl.localhost` from the Windows daemon.**
  Rejected by ADR-0032 §3 and confirmed by measurement: git refuses with
  `dubious ownership`, the tree walk does not finish in two minutes, and the
  project identity splits. This is not a performance trade-off; the ADE
  does not function.
- **The WSL daemon dials out to the Windows daemon** (the ADR-0032 control-plane
  shape, applied locally). Rejected on measured cost, not on principle. WSL
  cannot reach the Windows `127.0.0.1`, so the Windows daemon must bind
  non-loopback — which flips it out of `AuthPolicy::Localhost` and makes the
  operator authenticate to their own desktop, exposes the listener to the whole
  LAN on `0.0.0.0`, or pins it to a NAT gateway address that changes across WSL
  restarts. It also exposes the listener to every **sibling distro** (a
  `docker-desktop` distro shares that NAT). The inbound direction costs none of
  this. Phase 2's dial-out remains right for a *remote* control plane, where
  there is no shared loopback to exploit.
- **A stdio transport: the Windows daemon spawns `wsl.exe … --peer-stdio` and
  speaks the protocol over the child's pipes.** Rejected: it needs no port and
  no token, but it makes the Windows daemon the parent and supervisor of the
  peer — the exact opaque-process-tree shape ADR-0032 rejects — and the peer
  dies with its Windows parent.
- **A new wire format (protobuf or similar) for daemon-to-daemon traffic.**
  Rejected: [ADR-0036](0036-workbench-daemon-integration-protocol.md) already
  defines a protocol whose frames carry exactly what this needs, including RAW
  BYTE output. A second encoding at a second seam buys nothing and adds codegen.
- **One shared secret for both daemons.** Rejected: ADR-0032 requires a
  per-daemon revocable credential.
- **Waiting for the Phase 2 control plane.** Rejected: it requires hosted
  infrastructure and enrollment to solve a problem contained entirely within one
  laptop. This ADR is a strict subset of that shape and should converge with it.
- **Making agent availability a hard gate in the ADE.** Rejected: a probe
  is a snapshot, an operator can install a CLI without restarting a daemon, and
  the spawn-time error already exists. A wrong gate blocks work; a wrong signal
  is merely stale.

## Consequences

- The operator sees every project on the machine in one ADE, with each
  operation executing natively where the project lives.
- **Credentials are duplicated per environment, permanently.** `gh`, and every
  vendor's session store, are per-HOME; they expire and drift independently.
  This has no technical fix and is the standing cost of two environments.
- **Usage must federate or it lies.** The usage resolvers read the HOME of the
  process that runs them, so an unfederated aggregate silently omits everything
  spent in WSL. Partial numbers presented as totals are worse than absent ones;
  usage federation is in scope, not a follow-up.
- **Vendor parity is environmental and now visible.** The roster surfaces the
  difference rather than resolving it — installing a CLI in a distro stays the
  operator's job.
- The two daemons must be upgraded together, and the handshake makes that
  legible instead of mysterious.
- `ralphy init` gains its full weight inside WSL: it is the existing gate that
  validates git, python, `gh` auth, the remote, and vendor presence and login
  for that environment. Note that it registers the repo *before* evaluating the
  gate, so a repo appears in the daemon even when the gate blocks — with §6 the
  UI tells that story correctly instead of offering an agent that cannot run.
- The security posture is unchanged, not improved: same-user code can read a
  peer descriptor, and on `/mnt/c` it cannot be mode-protected at all.
- The first HTTP client enters `ralphy-daemon`.

## Amendment (2026-07-29): the federated repo surfaces

A repo ref is the routed key: `<daemon_id>/<slug>` names a peer repo, while a
bare slug names a local repo.

`POST /api/peer/command` carries the existing `protocol::Command` JSON. There is
no second wire format.

File watches use `POST /api/peer/tree/poll` and `POST /api/peer/tree/close`.
Long polling keeps the existing HTTP transport; a WebSocket client would add a
second transport dependency.

`POST /api/peer/command` resolves repos against its local registry only. It
never re-routes a command to another peer.

## Amendment (2026-07-29): peer-owned PTY sessions

An agent session for `<daemon_id>/<slug>` is opened through an authenticated
peer WebSocket to `/ws/session`; the local daemon upgrades the browser only
after that peer handshake succeeds. It then relays WebSocket frames unchanged.

The owning daemon's numeric session ID remains authoritative. Reattach and close
pair that ID with the composite repo ref, so equal numeric IDs on two daemons
remain distinct. `GET /api/sessions` federates peer rows and `POST
/api/sessions/close` routes by that same pair.

Every attachment starts with a `session-open` command carrying the owning
daemon ID and environment, before scrollback or live output. Deliberate
`session-end` commands retain that identity. This wire/schema expansion bumps
the peer protocol to version 2, so a version-1 daemon is diagnosed rather than
accepted with missing ownership metadata.

Proxy teardown is detach-only. Browser close, peer close, transport error, or
local-daemon shutdown drops the two bridge sockets but never invokes peer
session close; the peer-owned child and ring buffer therefore survive a browser
reconnect and a replacement local proxy.

## Amendment (2026-07-29): federated execution and environment awareness

Peer protocol version 3 adds the remaining environment-aware surfaces. A
version-2 daemon is refused rather than accepted with an ADE that appears
complete while silently lacking these contributions.

- `run`, `triage`, and `push` for a composite repo use the peer's authenticated
  `/ws/command` socket. The local daemon rewrites only the repo to its bare slug
  and relays the existing `spawned`, `output`, `error`, and `exited` frames.
- Authenticated `GET /api/peer/usage` returns one daemon's contribution only.
  Browser-facing `GET /api/usage` folds those contributions concurrently,
  stamps their source daemon without overwriting an emitted identity, and
  includes `{daemon_id, environment, why}` under `missing` for every peer that
  fails or serves malformed data.
- `GET /api/agents?repo=<repo-ref>` routes to the owning daemon. Each row's
  `available` and optional `reason` are presence signals computed by that
  daemon's program locator; they are never a launch gate.
- A peer free console is the sole locally hosted exception. The local daemon
  obtains the peer-computed path and typed WSL distro, then spawns `wsl.exe`
  with argv `-d <distro> --cd <path>`. Its local session record keeps the
  composite repo and peer environment for listing, reattach, desk persistence,
  and window chrome. Agent sessions continue to run on the owning daemon.

## Amendment (2026-07-31): what the live capstone changed

Five corrections from the #353 capstone, the first live run against a real WSL
peer. Full evidence and the host-vs-design sorting are in
[0052-local-fleet-validation.md](0052-local-fleet-validation.md).

- **§2 — the relay also takes the port.** `localhostForwarding` publishes the
  peer's listener on the *Windows* loopback at the same port, and both daemons
  default to `DEFAULT_PORT`. Windows-first fails **silently**: the local daemon
  dials its own port, reaches itself, and misreports the peer's credential as
  rotated. A descriptor announcing loopback on the port this daemon bound is now
  refused before a socket is opened, and `--port` is a required part of the WSL
  peer bring-up.
- **§3 — the distro name is captured at install, not detected at boot.**
  `WSL_DISTRO_NAME` is a login-session variable that `systemd --user` does not
  inherit, and nothing inside a distro can name itself. `ralphy daemon install`
  pins it into the unit. Without this the descriptor carries no `NudgeSpec` and
  §4's nudge has no path at all.
- **§1/§5 — a peer's filesystem facts may only come from that peer.** The
  federated list re-derived `reachable` from whether the peer *daemon* answered
  and dropped `branch` entirely, so a peer repo whose directory was gone read as
  healthy. A peer row now carries the owner's verdict, and is reachable only when
  the peer is live and the peer says its path is.
- **§6 — the divergence is bidirectional, and the false positive is the
  dangerous one.** This section was written for a CLI the daemon refuses though
  it works interactively. The reverse is worse: an npm shim found off `PATH` whose
  `#!/usr/bin/env node` interpreter is equally off `PATH` is reported available
  and cannot start. A child now gets the one directory ralphy resolved its
  program from.
- **§4 — `vmIdleTimeout` is the dominant lifecycle risk, not lingering.** With a
  30 s idle timeout the distro dies and takes the daemon with it, measured with
  lingering enabled throughout. The §4 machinery is correct; the framing that
  puts the two risks on equal footing is not. Lingering remains a prerequisite,
  but it is the lesser one, and neither the daemon nor the nudge can see or
  change the idle timeout.

## Amendment (2026-09-21): the nudge holds a handle — A5's keepalive rejection reversed

The validation's A5 rejected a keepalive: it "would both defeat [the operator's
`vmIdleTimeout`] and collide with §4's *nudge, never supervise*", and reframed
the question as "does the peer come back?" rather than "does it survive?". Two
facts, both measured on the reference host on 2026-09-21, retire that framing.

**The peer had been surviving all along — by accident.** The WSL distro ran
without a break from Windows logon on 09-18 to 14:44 on 09-21, and the thing
holding it was not lingering, not the unit, not anything the fleet code does:
it was an ADE *console* opened on the `WSL: Ubuntu-22.04` environment from
the Windows daemon, whose PTY child is a `wsl.exe`. WSL keeps a distro running
only while some Windows-side `wsl.exe` holds a session in it; `systemd --user`
units do not count, lingering or not. `taskkill /T` on the Windows daemon for a
release upgrade killed that console, and from then on every wake lasted ~20 s:
the nudge's own `wsl.exe -e systemctl --user start` exits at once, and
`vmIdleTimeout=30000` ends the distro — measured three times, the distro and
its `7357` gone between the +10 s and +20 s probes.

**"Comes back" is no longer enough.** Since the *peer-owned PTY sessions*
amendment, a peer holds live state: a console on a peer repo is a PTY inside
the distro, and a claude session with an hour of context dies with it. A 4 s
cold boot brings back the daemon, not the session. That is what the operator
sees — `[session closed]` twenty seconds after a wake that reported `ready` —
and it is the promise A5's reframing quietly broke.

**Decision.** The nudge holds a handle: one detached, idle
`wsl.exe -d <distro> -e sleep infinity` per distro, spawned with the same
no-window/null-stdio shape as the nudge and, like it, never waited on and never
signalled. It is opened

- by every nudge (`POST /api/fleet/nudge`), *before* the unit start — a stopped
  distro boots on the keepalive alone, and systemd (lingering, unit enabled)
  brings the daemon up under it, measured `200` on the peer port with no
  `systemctl` invoked; the unit start after it still covers a running distro
  whose unit is down;
- at every daemon start, for every announced peer that advertises a `NudgeSpec`
  (skipping the daemon's own descriptor — a WSL daemon writes into the same
  store). This replaces the documented Windows logon task, whose
  `wsl -d <distro> true` woke the distro and exited, holding nothing.

Idempotent per distro: a nudge per chip click plus one per daemon start adds up
to one `wsl.exe`, not one per event; a keepalive that exited (`wsl --shutdown`,
a renamed distro) holds nothing and is replaced on the next ensure. The handle
outlives the daemon that opened it (verified: the spawning parent killed, the
`wsl.exe` orphan kept the distro up for the following four minutes), so a
`ralphy daemon restart` does not cost the peer its sessions; a `taskkill /T`
still does, and the next daemon start reopens it.

**Why this is not supervision.** §4's line was never "hold nothing"; it was
"supervise nothing": no parenting of the daemon, no signals, no restart policy
across the boundary. The keepalive is a session handle, exactly what a terminal
or an ADE console already is, and the daemon inside remains systemd's. On
A5's other objection — defeating the operator's own `vmIdleTimeout` — the
timeout is not defeated any more than a terminal defeats it: WSL idles a distro
nobody is using, and a distro whose daemon an operator registered as a peer is
in use. What `vmIdleTimeout` still governs is a distro whose peer was
*unregistered* (descriptor removed) — nothing holds that one.

**Consequences.** `docs/daemon.md` drops the `wsl-wake-ralphy` task. A5's cold
start work stands (`asleep`/`unreachable` split, the readiness wait, the chip);
its rejection paragraph is superseded by this amendment, recorded here rather
than edited there so the validation reads as it was written.

## Amendment (2026-09-29): peers on other machines

[ADR-0067](0067-peers-on-other-machines-through-ssh.md) extends this ADR to
daemons on other computers (a VPS, a second computer on the network). "Local"
now names the path, not the machine: a peer is any daemon the local daemon
reaches over its own loopback, through WSL's relay or through an SSH local
forward that the local daemon holds (a **peer tunnel**). The peer client stays
loopback-only and the protocol is unchanged. ADR-0067 also closes, for those
peers, the trust gap §3 accepted for WSL: a peer behind a tunnel requires its
token even on loopback.

## Amendment (2026-10-01): the next daemon adopts the keepalive

The 2026-09-21 amendment says the keepalive is "idempotent per distro" and that
it outlives the daemon that opened it. Both are true inside one daemon, and
together they were false across daemons: the registry of handles is in memory,
so the next daemon started empty and spawned a second keepalive next to the one
still running. Measured on the reference host on 2026-10-01: nine keepalives
for one distro. One more is left behind by every daemon exit that is not a tree
kill: the end of a Windows job, an update hand-over, a crash.

**Decision.** The keepalive's pid is written to the store, in
`keepalive-<distro>.pid`. When a daemon holds no live keepalive for a distro, it
reads that file first. A pid that is alive and runs `wsl.exe` is adopted and
nothing is spawned. Any other pid is replaced by a new keepalive, and the file
is rewritten. An adopted keepalive is only observed, never signalled, so the
rule "supervise nothing" still holds.

**Correction.** The 2026-09-21 amendment says a `ralphy daemon restart` does not
cost the peer its sessions. That restart ends the old daemon with a tree kill,
so the keepalive that daemon spawned ends too. The peer keeps its sessions only
because the new daemon opens a keepalive within seconds of starting, well inside
`vmIdleTimeout`.

## Amendment (2026-10-10): the reply shapes belong to the protocol version

§3 makes the protocol version the compatibility gate, and the daemon compares
only that number, not the build. The local daemon passes many peer replies on
to the page as the peer wrote them: the one-reply verbs of a peer repo, the
registry verbs that name a peer, the frames of a spawn verb, the
`/ws/session` frames, and `GET /api/agents?repo=`. The page reads them through
its own types and does not check them at run time. So the gate holds only if
the same version means the same reply shapes. Under version 3 it did not.
About 27 changes went in with no raise, for example: `file.read` got
`encoding` and `bom`, a refused write got `char_index`, `tree.list` entries
got `ignored`, `session-open` got `name`, `checkout`, `watch` and `replay`,
and new verbs (`tree.find`, `note.read`, `dir.list`, `project.add`…) were
added. A version-3 peer of an older build sends replies that the page types
call impossible, or answers "unknown verb". The full list is in the commit
that raised the version to 4.

**Decision.** The shape of a reply that a peer can answer belongs to the
protocol version.

- **The default is a raise.** A change to such a reply (a field added,
  removed, renamed, or given another type) raises `PEER_PROTOCOL_VERSION`. The
  page types stay strict: a field the daemon always sends is required.
- **The exception is a new optional field.** A change may keep the version
  when each change is a new field that the page reads as optional, and the
  page is correct when an older peer does not send it. The commit says why.
  ADR-0067 M3 (`socket` in `describe`) is this case. A Rust reader of a peer's
  reply keeps `serde(default)` on such a field (`HostedSessionInfo` in
  `routes/api_sessions.rs`, `store_from_repos_json` in `fleet.rs`).
- **A test makes the choice visible.** The test
  `peer_reply_types_are_pinned_to_the_protocol_version` in
  `crates/xtask/tests/ratchets/` hashes the page types that read a reply a
  peer wrote (`PEER_REPLY_TYPES`) and compares the hash and
  `PEER_PROTOCOL_VERSION` with a pinned pair. A changed type fails it until
  the pin names the new hash, with a new version or with the same one. A raise
  with no changed type also fails it until the pin names the new version. A
  type that a listed type names must be listed too.

Version 4 pays for the version-3 changes above. A version-3 peer is refused
until it is updated, with the message §3 already gives.

**A new verb keeps the version.** A new verb adds a key to `DaemonReplies`,
and that changes the hash. It does not change a reply that a peer already
sends. An older peer answers the new verb with
`{ status: "error", message: "unknown verb" }`, and the page shows that as a
refusal that names the older daemon. So the version stays, and the commit that
adds the verb says why and pins the new hash with the same version.
`file.stat` and `tree.size` (ADR-0036, amendment of 2026-10-15) are the first
verbs added this way after version 4.

## Amendment (2026-10-31): a peer's consoles and spawned verbs go over its page socket

The page talks to its daemon over one socket, `/ws`, and opens a numbered
channel on it for each console, tree and spawned verb (ADR-0082). The local
daemon still dialled a peer's older routes: `/ws/session?<query>` for a
relayed console and `/ws/command` for a relayed spawn verb (#830). Those
routes go, so the relay moves to the peer's `/ws` too.

**Decision.**

- **One page socket per relay.** For each relayed console or spawn verb, the
  local daemon probes the peer, dials the peer's `/ws` with the peer's bearer
  token, and sends one bare `channel.open {channel: 1, kind, ..fields}`: kind
  `console` with the fields of a console open, or kind `spawn` with
  `command`. The relay ends with `channel.close`, then the socket's Close.
  The one client is `peer::client::open_channel`, in the one seam that dials
  a peer (§2).
- **The client reads channel 1 only.** It joins the peer's pieces into whole
  inner frames, drops the peer's channel 0 (its heartbeat and pushes), and
  answers the peer's pings itself. A `channel.closed` for channel 1 ends the
  relay; before any frame, the reason `refused` is a refusal of the open.
- **The protocol goes from 4 to 5.** A peer of version 4 takes a `/ws`
  socket but ignores `channel.open`, so a relayed console would wait forever.
  With version 5 the handshake refuses that peer with the message §3 gives.
  No reply type changes: `PEER_REPLY_PIN` keeps its hash and names version 5.

**Rejected: one shared socket per peer.** It needs a part that owns the
socket's life and reads it for every relay, a fair writer of its own, and a
rule for what one failed relay does to the others. One socket per relay keeps
the failure model of the older routes: each dial probes, fails and is
diagnosed alone. A shared socket can come later with no protocol change.

**Two limits.** The routes go in the same release as the move, with no
release in between. So a page of rc.41 that is open during the update reloads
once, because the build id changes. And a peer daemon of rc.41 is refused
until it is updated: `scripts/update-ralphy.ps1` updates the WSL peer, and a
host reached over SSH is updated with `ralphy host`, as for every raise.
