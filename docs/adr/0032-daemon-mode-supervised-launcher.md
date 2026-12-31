# Daemon mode: a supervised launcher, never a runtime

Status: accepted (design interview 2026-07-09; implemented).

Amended by ADR-0102 (proposed: §8, the first start names the daemon; S4 of the 2026-11-30 amendment, a shared host starts and the ADE setup arms the TOTP seed).

Amended by ADR-0109 (proposed): §4, the amendment of the session gate and the ASVS baseline, and the security-audit amendment of 2026-09-21: the daemon token, the TOTP seed and its pending seed, and the password hash are sealed secrets of the store; the operator replaces the token and the seed once, through the pending seed flow.

Ralphy gains a resident "department": a process that survives between runs,
starts with the OS, and gives the operator remote reach — triggering
operations from anywhere, driving interactive agent CLI sessions from a phone
browser, and eventually a web control plane over a fleet of machines. This is
the daemon ADR-0019 explicitly deferred ("a future daemon is just a periodic
invoker of the same emission paths") and ADR-0026's ethos constrains ("the
run, not the cron"). This ADR promotes the deferral to a decision and fixes
the surface before implementation slices, in the ADR-0026 manner. Vocabulary
(**Daemon**, **ADE session**, **Control-plane tunnel**, daemon
identity) is defined in [CONTEXT.md](../../CONTEXT.md); this document records
the decisions.

## Decision

### 1. A launcher, never a runtime

`ralphy daemon` is a top-level subcommand of the same binary (the ADR-0026
argument verbatim: a department gets a noun, not a flag), with
`install`/`status`/`uninstall` for OS autostart, mirroring `schedule`. It is a
**supervised launcher**: a remote command makes it spawn an ordinary
run-scoped child process — the same `ralphy run --if-idle` invocation a cron
timer would fire. The run's execution loop, the adapters, and the core never
move into the daemon's process; a daemon crash never takes a run down with
it. "The run, not the cron" survives the daemon because the daemon *is* the
cron's replacement, not the run's host.

**Rejected: the hosting model** — runs executing inside the daemon process.
It would force the run lifecycle to become embeddable, promote PTY from
adapter capability to process infrastructure (against CONTEXT.md's execution
mode boundary), and couple every in-flight run's stability to the daemon's.

### 2. ADE sessions: curated launcher, tmux-model persistence

The daemon hosts **ADE sessions** — human-driven interactive agent CLI
sessions (Claude/Codex/OpenCode) rendered in a browser via xterm.js. The
curated launcher (repo × agent, one click) is the product; a free console is
a separate, explicit session kind, not the default. The curated form is an
intent-and-surface boundary, not a hard security boundary (an interactive
agent with permissions *is* a remote shell in practice) — recorded so nobody
mistakes it for one.

Sessions belong to the daemon, not the connection: the PTY (via the existing
`ralphy-pty`, `portable-pty` 0.9) and a scrollback ring buffer survive a
dropped WebSocket, and a reconnecting browser **reattaches**. This is the
requirement that makes mobile/travel use real — a session must outlive every
4G tunnel — and it resolves the "waiting on a human" workflow: a session
opened at the desk in the morning is answered from the phone in the
afternoon, same session.

### 3. One daemon per environment; WSL is just Linux

WSL gets **its own daemon** — the plain Linux build, systemd unit, own
`~/.ralphy` — not a Windows daemon reaching across the boundary. No `\\wsl$`
registry reads (they fail when the distro hibernates), no `wsl.exe` spawn
recipes (opaque process trees, signal quirks). Each daemon does only what is
native to its OS; the control plane groups a machine's daemons by host. A
resident daemon inside the distro also keeps WSL from idle-terminating —
desired for remote access. The one seam: the distro must be woken at Windows
logon (a one-line scheduled task), documented, not architecture.

The daemon's **repo registry** is passive: every `init`/`run`/`triage`
upserts its repo into the daemon-readable global store, keyed by the ADR-0008
project identity (`owner/repo` slug) with `path` as a mutable attribute — a
moved repo self-heals on its next run. Entries are never auto-deleted, only
marked unreachable; removal is a human act. `ralphy daemon add` exists only
for registering a repo before its first run.

### 4. Exposure: local listener first, outbound tunnel second, inbound never

The daemon **never opens an internet-facing port and never implements TLS**.
Two transports over one transport-agnostic protocol (channel-multiplexed
terminal streams + control commands + presence heartbeat):

- **Phase 1 — self-sufficient local daemon.** An axum HTTP+WebSocket listener
  bound to `127.0.0.1` by default, serving an embedded minimal UI (static
  HTML + xterm.js, embedded like `assets/prompts`). Non-localhost bind
  (`--bind` / `daemon.toml`, e.g. a Tailscale interface IP) is explicit
  opt-in and **requires a bearer token** (generated at install); localhost is
  exempt. Personal remote access works in this phase via an overlay VPN with
  zero extra code.

  **People vs. machines (issue #179).** Over a network bind the two client
  kinds authenticate differently:
  - **Machine clients** (the phone `run` trigger, CloudEvents consumers, curl)
    keep the **static bearer token, unchanged** — one `Authorization: Bearer`
    header per request.
  - **Browsers** get an interactive **login screen**. The core factor is
    **TOTP** (RFC 6238, Authy/Google Authenticator); an operator-set
    **password is an optional second factor** (defense-in-depth, the weakest /
    highest-friction link — TOTP first, password opt-in). A valid login mints a
    **signed, stateless, short-TTL session cookie** (`ralphy_session`): value
    `1.<exp>.<HMAC-SHA1(token, "1|<exp>")>`, signing key = the daemon access
    token, verified by recompute + constant-time compare + `exp > now` — **no
    server-side session store** (re-minting the token invalidates live cookies,
    accepted). TTL is a fixed 12h. The cookie is `HttpOnly; SameSite=Strict;
    Path=/` but **not `Secure`**: the daemon never does TLS (this §4) and rides
    Tailscale/localhost for transport confidentiality.

  **Posture: recommended default, operator's choice.** TOTP (+ optional
  password) is the recommended hardening for a network bind and is documented
  as best practice, but it is **opt-in, never forced**: a network bind resolves
  to the session policy only once a TOTP seed is enrolled (via `ralphy daemon
  setup`, mint-once like the token); with no seed a network bind stays
  bearer-only — the operator is never denied the bearer-only trade-off they
  accept. Localhost stays frictionless (no login, no token).
- **Phase 2 — control-plane tunnel.** The daemon dials **out** (WSS, 443) to
  the control-plane relay and the same protocol rides the tunnel (the GitHub
  Actions runner / Cloudflare Tunnel pattern). The relay is a stateless
  bridge; session state stays in the daemon. The relay host sits in the trust
  path and is therefore critical infrastructure.

**The cross-site gate names the daemon by its BIND, not by loopback.** Loopback
is not a trust boundary against the operator's own browser: any page they visit
can address the listener, and a WebSocket handshake is never CORS-preflighted
(RFC 6455 §10.2 puts the origin check on the server). So every request is
refused unless its `Origin` and `Host` name this daemon. The accepted set is
**derived from the bind**: a loopback bind accepts the loopback spellings; a
specific network bind accepts that address and *drops loopback*, which it does
not answer on. Pinning the set to loopback would refuse the browser this section
exists to serve — the Phase 1 remote-access path is precisely a network bind
over an overlay VPN.

Reaching the daemon by **name** is an explicit declaration: `--allowed-host`,
repeatable, empty by default. That allowlist *is* the DNS-rebinding boundary — a
literal address cannot be rebound to, but a name can, so an undeclared name is
refused however it resolves. Same shape as the `server.allowedHosts` allowlist
Vite added for CVE-2025-24010: fails closed, and the operator opts in per name.
A declared host matches on the host alone (whatever fronts the daemon rewrites
the scheme to https and drops the port to the scheme default, neither of which
this listener can see); a derived spelling stays pinned to this listener's scheme
and port. Declare the **exact** hostname: a wildcard suffix would admit every
other tenant of a shared tunnel domain, on `Host` *and* on `Origin`.

**A reverse tunnel inverts the shape §4 assumed, and the two providers behave
oppositely.** A tunnel (dev tunnels, ngrok, Cloudflare Tunnel) has its agent dial
**out** and forward to a daemon still on **loopback**, so there is no network
`--bind` and therefore no `for_bind` token requirement — `AuthPolicy::Localhost`
resolves, which authorizes everything without a credential, while the endpoint is
published on the public internet. What the daemon then sees depends entirely on
the provider. Measured 2026-07-26, forwarding a probe that echoed its received
headers:

| | `Host` | `Origin` | true hostname |
| --- | --- | --- | --- |
| **dev tunnels** | `localhost:<port>` | `http://localhost:<port>` | `X-Forwarded-Host` only |
| **ngrok** | the public hostname | the public hostname | preserved in place |

So `--allowed-host` is **required for ngrok** (and Cloudflare Tunnel, which
preserves `Host` by default) and is a **no-op for dev tunnels**, which rewrites
both headers to loopback before the daemon ever sees them.

That rewrite has a consequence worth stating plainly: **dev tunnels launders the
origin.** Every remote request arrives indistinguishable from the operator's own
local browser, so the cross-site gate above is *inert* behind it — it cannot tell
the operator from an attacker who has the URL. Counter-intuitively this makes
ngrok the safer provider for this daemon: preserving the origin is what keeps the
control working. Behind dev tunnels the login gate (amendment §A) is **the only**
credential in the path, so in that mode it is not optional. The provider's own
access control (a private dev tunnel requiring a sign-in) is an outer layer, not
a substitute.

Making the gate meaningful behind a rewriting tunnel would mean trusting
`X-Forwarded-Host`, which is sound only under a declared premise (the operator
states a tunnel fronts the daemon). Deliberately **not** done here: an
undeclared `X-Forwarded-*` is attacker-settable, and this ADR does not yet own
that declaration.

**The accepted trade-off, stated so it is not mistaken for an oversight.** A
reverse tunnel is **a personal remote-access path, never a public or production
one**. It is not ideal and it carries real risk: the endpoint is on the public
internet, and behind a rewriting provider the origin gate cannot help. That is
accepted knowingly, and the mitigation is **TOTP** — the login gate is what
stands between the published endpoint and the daemon, which is exactly why this
mode is the one place it stops being optional. Ralphy does not deny the operator
this path (it is theirs to choose, per the posture in §4 above); it refuses to
let them take it *unknowingly*. Anything facing real users is Phase 2's
control-plane tunnel, which was designed for it — not this.

**Rejected: direct internet exposure** (inherits the whole attack surface for
one user) and **building the relay first** (two systems in the dark; Phase 1
matures the protocol with a real user before it becomes a contract).

### 5. The tunnel carries only what is interactive

Run telemetry does **not** move into the tunnel. Runs — daemon-spawned or
not — keep their own CloudEvents sink (ADR-0019, unchanged), so a daemonless
cron run stays observable and the events contract never forks. The tunnel
carries terminals, commands, and daemon presence: the things that need a
resident process and a round trip. One additive stitch: a daemon-spawned run
carries `emitter.daemon_id` in its CloudEvents (injected via the child's
environment), letting the platform correlate run ↔ fleet daemon without
host/PID guessing; cron/manual runs simply lack the field.

**Live logs, Part A only (issue #180).** A run the daemon spawns streams its
merged stdout+stderr over the existing `/ws/command` socket as transient
`status:"output"` frames, so the UI shows the live log of a run it fired — no
new on-disk log/history store, CloudEvents stay the sole run-history source.
This is bounded to runs the daemon spawned: cross-cutting/external run
observability (Part B) is **deferred entirely to the events platform**, with
no daemon-side CloudEvents mirror. The stream never weakens teardown — a
detached drain reads the child's pipe to EOF regardless of client presence, and
no path kills the child (the child ignores `SIGPIPE`, so a daemon crash yields
a non-fatal broken-pipe write, not a kill).

### 6. Remote command vocabulary v1: only what cron could already fire

The daemon accepts: `run` (spawns `ralphy run --if-idle`), `triage` (spawns
`ralphy triage --if-idle --yes`), `queue` (spawns `ralphy issues --push`),
plus daemon-native verbs (list/open/reattach/close ADE sessions,
status, registry). These are exactly ADR-0026's blessed invocations — the
overlap guard and the triage trust act come along for free, and the daemon
gains **no powers a scheduled timer lacks**, so authorization stays binary
(may talk to this daemon ⇒ may use the whole vocabulary).

**Deliberate exclusion: no remote kill.** Killing a run mid-flight leaves the
tree and branch in arbitrary state; Ralphy's stop mechanisms remain
`stop-before` and non-green stops. If remote kill ever justifies itself, it
is its own decision with a strong confirmation, never a v1 fat-finger.

The vocabulary also carries a read-only **forge query** family (design
interview 2026-07-09, second pass): request/response verbs — issues in any
state, an issue's full thread, labels, branches — answered by the daemon with
the operator's local forge auth, so the control plane keeps holding no forge
token (the ADR-0019 stance, extended from push to pull). Verbs are named in
Ralphy's vocabulary, parameterized and paginated, each backed by a **fixed
read-only invocation** with the repo always resolved from the repo registry;
GitHub is the only implementation, behind a forge-neutral contract.
Authorization stays binary because nothing in the vocabulary writes.

**Rejected: a raw forge passthrough** (arbitrary GraphQL / `gh api` relayed
by the daemon). Two independent reasons, either fatal: (1) the operator's
forge auth can *write* — and GraphQL carries queries and mutations through
one endpoint, so proving a relayed query harmless means building an
inspection guardrail that fails open, versus an allowlist that fails closed;
(2) raw queries are written in the forge's dialect, so the passthrough
maximally couples the control plane to GitHub — the forge-portability
requirement itself forces a Ralphy-owned vocabulary. Deliberately *not*
built now: a second forge implementation, a multi-impl trait, or a
constrained ad-hoc query verb — each is its own future decision with an
actual buyer.

### 7. Telegram commands live on the control plane

Telegram's `getUpdates`/webhook allows **one consumer per bot token**, so a
fleet of daemons cannot each answer the bot. The control plane owns the bot
(webhook — it has public HTTPS), authenticates by `chat_id`, resolves the
target daemon by **name**, and dispatches over the tunnel in the §6
vocabulary: Telegram is just another UI of the control plane. Consequence:
Telegram *commands* do not exist until Phase 2 — a daemon-side interim bot
would be throwaway and is not built. The per-run Telegram **notifier**
(ADR-0007, `sendMessage` push) is untouched and keeps working with no daemon
and no control plane.

### 8. Daemon identity and enrollment

Three layers, three audiences: `daemon_id` (ULID minted once at install,
persisted in `~/.ralphy/daemon.toml` — the machine key; credentials and
history reference it, humans never see it), a **name** (operator-given at
install, hostname-suggested, fleet-unique — enforced by the control plane at
enrollment — the handle humans *and models* address: "run X on *anvil*";
names colliding with command-vocabulary terms ("forge", "queue", "run"…) are
refused at enrollment, since the name exists precisely to be unambiguous to
models; renameable without touching the ULID), and an **emoji avatar** (picked by
number from a list at install; cosmetic). Models and humans speak the name;
machines speak the ULID — name→id resolves once at the control plane, so a
rename never breaks anything in flight.

Fleet admission is **enrollment**: the control plane issues a one-time,
short-lived code; `ralphy daemon enroll <url> <code>` exchanges it for a
long-lived **per-daemon revocable credential**. Revocation is per daemon (a
stolen laptop ≠ shutting the fleet). The credential lives in the global
store, mode 0600, **never under `.ralphy/`** (the coding agent's scratch
dir — the ADR-0019 exfiltration argument verbatim), and is stripped from the
environment of every child the daemon spawns, like `RALPHY_EVENTS_TOKEN`.

### 9. One platform, two data paths

The control plane (Phase 2, does not exist yet) is **one web application**:
CloudEvents consumer (ADR-0019/0020), tunnel relay, Telegram webhook, fleet
UI with xterm.js. The two data paths stay separate in protocol (§5) and
converge only at the destination — fleet presence (tunnel) beside run
telemetry (events) beside queue snapshots (`--push`) on one screen, one auth,
one deploy. A separate relay service was rejected: the fleet view would have
to join two services' data for one operator's benefit.

### 10. `crates/ralphy-daemon`: the async runtime is confined

The daemon is a new library crate, `crates/ralphy-daemon`, wired by
`ralphy-cli` as the subcommand. It brings the workspace's **first** async
stack — tokio (narrow features, not `full`), axum (HTTP + WebSocket upgrade
in one listener; tungstenite underneath) — and that stack is confined there:
`ralphy-core`, the adapters, and `ralphy-adapter-support` stay sync. The
crate depends on `ralphy-pty` for sessions (blocking PTY I/O bridged to tokio
via reader threads + channels) and reaches runs only by spawning `ralphy`
processes — it never imports the core. Cross-platform per CLAUDE.md: the
listener, session spawn, and autostart registration (a per-user HKCU `Run`
value on Windows / a systemd `--user` unit on Linux / a launchd agent on
macOS — amendment 2026-09-15) must work on all three, tested per the
CONTEXT.md helper-bin convention.

Windows autostart is a per-user HKCU `…\CurrentVersion\Run` value (no
elevation, hidden console via `pwsh -WindowStyle Hidden`), chosen over a
machine-level `/SC ONLOGON` Task Scheduler task because the daemon is a
per-user loopback resident, not a machine service — systemd `--user` on
Linux/WSL already has this property (#177).

"Never imports the core" stands; the **leaf-crate exception** now also covers
`ralphy-run-snapshot`, the serde-only crate owning the run-snapshot document
the CLI writes and the daemon reads ([ADR-0047](./0047-run-state-snapshot-channel.md)
§10) — one wire shape with one definition, alongside `ralphy-pty`,
`ralphy-proc-util` and `ralphy-usage-scan`.

## Consequences

- The surface is fixed before slices: subcommand shape, session model,
  registry mechanics, bind/auth rules, command vocabulary, identity scheme,
  and crate placement are decided here, not re-decided per slice.
- **Phase 1 is independently shippable and useful** (local bench + overlay
  VPN remote); Phase 2 (control plane, tunnel, enrollment, Telegram
  commands) builds against a protocol that already has a working client.
- ADR-0019 §Rejected's deferred daemon is hereby resolved: the daemon is the
  periodic-invoker shape that decision reserved space for, and the events
  contract does not move.
- ADR-0007 and ADR-0026 are untouched: the notifier keeps pushing per-run;
  `schedule` keeps registering OS timers for operators who want timers —
  the daemon replaces neither, it adds a remote trigger with the same blessed
  invocations.
- `docs/events.md` gains one additive field (`emitter.daemon_id`, present
  only on daemon-spawned runs) under its existing additive-evolution rules.
- New vocabulary lands in CONTEXT.md (**Daemon**, **ADE session**,
  **Control-plane tunnel**), and **Emitter identity**'s "no persistent
  instance id" caveat is amended: the persistent key is the daemon's, run
  events stay keyed by `runid`.

## Amendment: session gate on loopback, session epoch, and an OWASP ASVS L1 baseline

Status: proposed (2026-07-14; #179 hardening follow-up, ADE Phase C).

The §4 login/session model shipped correct but minimal: localhost was always
frictionless, `require_login` was *derived* from "network bind + TOTP seed"
(never a stored choice), enrollment committed the seed on "show QR" (no proof
of possession), and a cookie could only be invalidated wholesale by re-minting
the access token. This amendment fixes those four gaps and pins the login +
session surface to **OWASP ASVS Level 1**, guided by the Authentication,
Session Management, and MFA/TOTP cheat sheets — L1 is the honest target for a
single-operator daemon on loopback/Tailscale with no TLS. The §4 posture
("recommended default, operator's choice") is unchanged in spirit and *extended*:
the operator may now also choose **more** hardening than the default, not only
less.

### A. The session gate is available on a loopback bind (opt-in)

**Require login** becomes a real, operator-set control that gates the browser
UI even on a `127.0.0.1` bind. When it is on **and** a TOTP seed is
confirm-enrolled (§C), the bind is served under the `Session` policy — the same
login screen a network bind shows — instead of `Localhost`. The default is
unchanged: with the flag off, localhost stays frictionless (no login, no token).
This is a *persisted* choice, so `require_login` is no longer derived: a marker
file `daemon-require-login` lives in the global store (mode 0600), and enabling
it still requires an enrolled seed (the server-side AC4 gate stays authoritative).

Gating a loopback bind gates **browsers** (the cookie path); local **machine**
clients (scripts, curl) must then present the access token as a bearer, exactly
as on a network bind. Enabling the gate therefore mints the access token if one
does not yet exist — locking down loopback is a deliberate act, and a locked
daemon that silently kept a token-free local socket would be a lie.

**The effective policy becomes swappable at runtime.** §4 captured the
`AuthPolicy` once at boot (immutable). To make the toggle take effect
immediately — turning Require login on logs the browser off *now* and the UI is
locked *now*, without a restart — the daemon holds its effective policy behind a
runtime-swappable cell (an `ArcSwap`/`RwLock`), which the auth middleware reads
per request. Toggling Require login, revoking TOTP, and re-minting the token all
swap the live policy. Revoking TOTP also turns Require login off, and a seed
that is gone in any other way keeps the live policy, or, while the first-run
setup is pending, the setup gate takes over: Require login on never means open
(#1521). This supersedes the "re-mint takes effect on next restart"
behavior.

### B. Session epoch: server-side invalidation without a session store

The stateless cookie (§4) could only be invalidated en masse by re-minting the
token. Add a **session epoch**: a monotonic counter persisted in the store and
mixed into the signed message, cookie format `1` → `2`
(`2.<epoch>.<exp>.<HMAC-SHA1(token, "2|<epoch>|<exp>")>`). `verify` recomputes
under the *current* epoch, so **bumping the epoch invalidates every outstanding
cookie instantly**. Logout, token re-mint, TOTP revoke, and disabling Require
login all bump it. This delivers OWASP-conformant logout (real server-side
invalidation, not merely a client-cleared cookie) and makes "log off now" true —
while staying stateless: the epoch is one integer, not a session table.

### C. Two-phase TOTP enrollment: prove possession before it counts

Enrollment no longer writes the live seed when the QR is shown. `enroll` mints a
**pending** seed (`daemon-totp.pending`) and returns the `otpauth://` URI once;
a new `POST /api/security/totp/confirm { code }` verifies a live code against the
pending seed and only then promotes it to `daemon-totp`. A pending seed never
counts as enrolled and never gates login; revoking or abandoning enrollment
discards it. This closes the lockout hole (an operator could "enroll" without
scanning and be locked out at the next network login) and matches OWASP MFA
registration: possession is proven before the factor is armed.

### D. OWASP ASVS L1 baseline for login + session

- **Login throttling.** `POST /api/login` is rate-limited (in-memory per-daemon
  backoff/lockout) and fails closed on the limiter. A 6-digit TOTP with ±1-step
  skew is otherwise online-brute-forceable — this is the highest-value item.
- **TOTP anti-replay.** The last accepted time-step is persisted and its reuse
  within the same window rejected (a captured code cannot be replayed).
- **Idle timeout.** Alongside the fixed 12h absolute TTL, a sliding idle window:
  the cookie is re-issued on activity and idle beyond the window forces
  re-login. The absolute cap is unchanged.
- **Password KDF.** PBKDF2-HMAC-**SHA1** at 600k is below OWASP's SHA1-specific
  guidance (~1.3M). New password records raise the iteration count to that floor;
  the stored `scheme$iter$salt$hash` header carries the count, so existing hashes
  verify under their recorded parameters and are upgraded on the next set. (Kept
  on SHA1 rather than switching to SHA256 — the count bump satisfies OWASP with
  zero new dependency and honors the module's stated no-overengineering non-goal;
  the format already versions the scheme if SHA256 is ever wanted.)
- **Already conformant, kept:** `HttpOnly; SameSite=Strict; Path=/`, generic
  auth-failure messages, secrets at mode 0600, a high-entropy signing key,
  session regeneration on login. **`Secure` stays omitted** (the daemon does no
  TLS and rides loopback/Tailscale, §4) and is documented as such; if TLS ever
  terminates at the daemon, the cookie gains `Secure` automatically.

**Rejected: a server-side session table.** A stored session id per login would
give per-session revocation, but it re-introduces the state §4 deliberately
avoids for a single-operator daemon; the epoch (§B) buys the one property that
mattered — instant invalidation — for one integer.

### Consequences of this amendment

- New store files (global store, mode 0600): `daemon-require-login` (the flag),
  `daemon-totp.pending` (in-flight enrollment), plus persisted session-epoch and
  TOTP last-step counters. All path-explicit and tempdir-testable like the
  existing token/seed/password stores.
- Cookie format is version-bumped `1` → `2` (epoch in the MAC); a `1.*` cookie
  no longer verifies (outstanding sessions re-login once).
- The effective `AuthPolicy` is runtime-swappable; the §4 "captured once at boot,
  immutable" property and the "re-mint takes effect next restart" behavior are
  superseded.
- `require_login` is now a stored choice, not derived from bind + seed; the
  `SecurityState { require_login }` surface reads the flag.
- One new route (`/api/security/totp/confirm`); `/api/security/totp/enroll`
  changes from "commit" to "begin (pending)".
- Localhost is no longer unconditionally token-free: enabling the gate mints the
  access token, and local machine clients then authenticate by bearer.

**Implemented.** The full amendment lands in one slice: §A (persisted flag,
loopback promotion + token mint, runtime-swappable policy), §B (session epoch,
instant invalidation on logout/re-mint/revoke/toggle), §C (two-phase enrolment),
and all of §D — login throttling, the PBKDF2 iteration bump, **TOTP anti-replay**
(the last accepted time step is persisted in `daemon-totp-laststep`; a code whose
step is not strictly newer is rejected), and the **sliding idle timeout** (cookie
format carries `iat`; each authorized request slides `exp` to `now + 30 min`
bounded by the `iat + 12h` absolute cap, re-issued at most once per minute).

## Amendment (2026-07-28, docs/adr/0054): a Stop button, and why §6 still holds

§6's **"Deliberate exclusion: no remote kill"** stands verbatim and is not
weakened. [ADR-0054](0054-cooperative-run-stop.md) adds a Stop button, and it
adds no remote kill: the new `run.stop` verb is a **Mutate** that spawns
`ralphy stop --runid=<id>`, a short-lived process which **writes a request** and
exits. The daemon signals nothing, kills nothing, and writes no repo state; the
RUN reads its own sentinel and reaps its own child.

The harm §6 named — "killing a run mid-flight leaves the tree and branch in
arbitrary state" — does not arise, because the run unwinds through the ordinary
teardown: a cooperative stop is a `StopReason`, so the branch is handed back
exactly as a non-green stop hands it back, with the working tree untouched and
the issue in flight left open.

§6's "strong confirmation, never a v1 fat-finger" clause is honoured by a
`confirm()` on the button.

The bare verb strings `stop` and `kill` remain unrepresentable in
`Verb::from_query`, and the test pinning that is unchanged. §5's teardown
invariant — no path kills a dispatched child — is likewise unchanged.

One note on §6's own reasoning: its "no powers a scheduled timer lacks"
justification for binary authorization was already superseded by ADR-0036 §7.
`run.stop` rides that corrected reasoning — stopping a run is strictly less than
what an ADE session already concedes.

## Amendment (2026-09-15): macOS is a daemon host; autostart is a launchd agent there

*Implemented 2026-09-16 (`crates/ralphy-daemon/src/autostart.rs`,
`Platform::Launchd`). CI's macOS job registers, probes and removes the agent
for real, which settles two of the open questions: `bootstrap` on an already
loaded label is answered by a tolerated `bootout` first (so a re-install is
the no-op the other two arms are), and `launchctl print`'s exit code is the
status probe. Still open, for an operator's Mac: whether Gatekeeper lets a
binary fetched by `ralphy update` (quarantine attribute) be launched by
launchd rather than from a terminal; and the pre-existing supervisor-versus-
`daemon restart` race, which macOS inherits unchanged from the systemd arm
(`KeepAlive.SuccessfulExit = false` mirrors `Restart=on-failure` exactly).*

§10 names two autostart registrations — an HKCU `Run` value on Windows, a
systemd `--user` unit on Linux — and CLAUDE.md's "cross-platform, always"
names the same two operating systems. Meanwhile the release workflow ships
`x86_64-apple-darwin` and `aarch64-apple-darwin` archives, `ralphy update`
knows their names, and `ralphy daemon install` on that binary writes a
systemd unit and fails on `systemctl`: the `not(windows)` arm in
`crates/ralphy-daemon/src/autostart.rs` is the Linux arm by accident of
`cfg`. A shipped binary whose one supervised-launcher entry point cannot
register is a promise the CI matrix does not cover.

Decision:

- **`Platform::Launchd`.** A `cfg(target_os = "macos")` arm writes
  `~/Library/LaunchAgents/dev.ralphy.daemon.plist` — `ProgramArguments`
  `[<exe>, "daemon"]`, `RunAtLoad`, `KeepAlive { SuccessfulExit: false }`
  (restart on failure, not on a clean exit — the systemd unit's
  `Restart=on-failure`), `EnvironmentVariables.PATH` pinned the way the
  systemd arm pins it (a login-item PATH is not the shell's), `StandardOutPath`
  / `StandardErrorPath` under `~/.ralphy/`. Install is `launchctl bootstrap
  gui/$UID <plist>`, uninstall `launchctl bootout`, status `launchctl print
  gui/$UID/dev.ralphy.daemon`. The systemd arm narrows to
  `cfg(all(unix, not(target_os = "macos")))`. A per-user launch agent, not a
  `/Library/LaunchDaemons` daemon, for the reason §10 gives on Windows: the
  daemon is a per-user loopback resident.
- **CI builds and tests on macOS.** `macos-latest` joins the matrix (since
  2026-11-03 in `release.yml`, before the packages, not on a pull request); the
  platform sentence in CLAUDE.md names three. The suite is spawn-bound
  (`docs/BUILDING.md`); the job is measured before anything is split.
- **Windows autostart falls back to `powershell.exe`** when `pwsh` is not on
  `PATH`. The `Run` value currently hardcodes `pwsh`; a Windows without
  PowerShell 7 registers a command that cannot start.
- **`ralphy schedule` on macOS stays cron.** cron exists there and the crontab
  arm already works; a launchd `StartInterval` timer would be a second
  scheduler backend for no new capability. `docs/scheduling.md` notes that
  macOS may prompt for Full Disk Access on cron's behalf — an OS quirk, not a
  code gap.

Rejected: "an external supervisor registers the daemon" as the macOS answer.
It is what a headless server does with systemd and what nothing else in this
ADR asks an operator to do by hand; the point of `daemon install` is that
the operator does not write a unit file.

Unchanged: §3 (one daemon per environment), §10's "never imports the core",
the WSL peer mechanics of ADR-0052 (not applicable on macOS; the environment
label already renders "macOS").

## Amendment (2026-09-15, issue #408, ADR-0063 §3): a session is launched in a checkout

`GET /ws/session?repo=…&agent=…&checkout=<name>` resolves the name against the
primary's `.ralphy/worktrees/` with the same resolver and confinement every
git-backed verb uses; an unknown or malformed name is `400 unknown checkout`
before any write (the Cursor indexing gate) or spawn. The child runs with the
worktree as `cwd`; the session record and the `session-open` frame carry the
name, re-announced on every reattach, so the console title reads
`<agent> · <name> · …` and a restart relaunches in the same tree (a relaunch
from a stale desk record opens in the primary). Gemini's owned home and
policy, and the Claude/Cursor opt-ins, read from the primary — a checkout has
no `.ralphy/`. The experimental `console_worktree` key in `repos.toml` and the
`claude --worktree` arm are retired: an old key still loads, is logged once at
startup and dropped on the next write.

## Amendment (2026-09-16): a remembered session kind ("keep me signed in")

§D fixed one session length: 30 min idle inside a 12 h absolute cap. The idle
slide happens only on HTTP requests through the auth middleware, so a
backgrounded tab, a locked phone or a closed browser ends the session after
30 min — on a phone reached through a dev tunnel, every time. The login card
gains an opt-in **"Keep me signed in"** box, unchecked by default. Checked, it
mints a **remembered** session: **7 days idle inside a 30-day absolute cap**.
The box changes the cookie's lifetime and nothing else: TOTP, password,
throttle and anti-replay gate the login exactly as before.

The kind is a claim inside the cookie, so it is bound by the MAC: the value
format is bumped `2` → `3` (`3.<epoch>.<iat>.<exp>.<kind>.<mac>`, kind `s`
standard / `r` remembered), a `2.*` cookie fails closed and outstanding
sessions re-login once — the same consequence §B declared for `1` → `2`. The
slide, the `Max-Age` and the re-issue hysteresis (60 s standard, 1 h
remembered) all read the kind from the claims; a standard cookie cannot be
promoted by editing its tag. Two presets, not two knobs: the lengths are
constants, not configuration, because a configurable TTL is a surface to
misconfigure and the two presets cover the two real situations.

What makes a 30-day bearer acceptable is §B: every path that should end a
remembered session already bumps the epoch — logout, password change, TOTP
revoke, token re-mint, disabling require-login — so "keep me signed in" is
never "cannot be signed out". Consequences worth stating plainly:

- **Logout stays global.** §D rejected a session table; the epoch invalidates
  all sessions or none. Logging out on the desktop ends the phone's remembered
  session too. That was already true; it is merely visible now.
- **A stolen cookie is a bearer for up to 30 days.** `HttpOnly`,
  `SameSite=Strict` and the epoch are the mitigations; there is no device or
  IP binding, and none is planned — the dev-tunnel path rewrites `Host` and
  `Origin`, so a binding would be either inert or a lockout.
- **`Secure` stays omitted** (§D): a cookie that rides a cleartext LAN bind
  now rides it for 7 days instead of 30 min. Same surface, longer window.
- Safari/iOS PWA: a server-set `HttpOnly` cookie should be exempt from the
  ITP 7-day cap on script-written cookies. Unverified on hardware; a HITL
  item, not a gate.

## Amendment (2026-09-21): the security audit — what changed, what was accepted

A graybox DAST pass over the live daemon and a whitebox pass over every
reachable interface (the `/ws/command` verbs down to `git`/`gh`, the PTY, the
peer routes, the embedded UI's sinks, and the agent-facing surface: what feeds
the planner). The guard held on every classic vector; what it found sits
either at a seam the guard does not cover or below it. Findings are numbered
as the audit numbered them, so the report and this record read together.

### E. Lowering the posture costs a fresh factor (F2)

The ambient session — a cookie up to 30 days old under the remembered kind, a
bearer that may have leaked — is enough to read and to work, not enough to
remove a factor. Once a live TOTP seed is armed, **token re-mint**,
**require-login off** and **TOTP revoke** demand the current 6-digit code with
the login's own anti-replay (strictly-newer step, §D) and throttle; once a
password is enrolled, **changing or clearing it** demands the current one, and
a `password` body that omits the field is a `400`, never a clear. Enabling the
gate and the first-time set stay free — bootstrap is not a downgrade.
Amended 2026-12-26: **confirming a new TOTP seed over a live one** demands a
code of the live one too, in the field `current`. It replaces the factor, so it
costs what removing it costs.
Amended 2026-12-31: **a change that something else undoes is refused with 409,
before the code**. On a network bind, or with `require-token`, an armed seed
keeps the login on when Require login is off, so "off" would only end every
login. The refusal spends no code and ends no login. The state says it first,
as `login_kept_by`. Checked by `the_login_off_is_told_before_the_change` and by
`crates/ralphy-daemon/tests/security_step_up/`.

Revoke is on the list because on a gated loopback bind it IS the gate: it
turns Require login off (§A). The recovery path for a lost authenticator is
the host, not the route — stop the daemon, delete `daemon-totp` in the store,
and run `ralphy daemon setup`; the operator's own machine was always the root
of trust here.

### F. Security response headers (F3)

One `map_response` layer over the router sets `Content-Security-Policy`,
`X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff` and
`Referrer-Policy: no-referrer` on every answer — API, WS upgrade, embedded UI,
and the guard's own refusals. The CSP allows the three shells' inline scripts
by sha256 hash, derived at first use from the embedded HTML after the parser's
newline normalization (a CRLF checkout must hash like an LF one), so
`script-src` never carries `'unsafe-inline'`.

What it buys, stated plainly: no framing, no exfiltration to a foreign origin
(`connect-src`), `base-uri`/`form-action`/`object-src` closed, and no injected
`<script>` tag. What it does not: Alpine's standard build compiles `x-data`
and `@click` through `AsyncFunction`, so `'unsafe-eval'` stays and an injected
Alpine attribute is still code — DOMPurify on every rendered markdown is the
control there. `style-src 'unsafe-inline'` (Alpine `:style`, Monaco, xterm,
mermaid), `worker-src blob:` (Monaco), `img-src`/`font-src data:` (the QR
code, Monaco's codicons) are each there for a named consumer. Remote images
in rendered markdown are blocked by default; the 2026-09-27 amendment below
makes them an opt-in. No HSTS — see the F6 decision.

### G. Logout needs a session (F5)

`/api/logout` leaves the login allowlist. It bumps the epoch for everyone
(§B), and a caller with no session has nobody to log off — allowlisted, it
was an unauthenticated global invalidation.

### H. Who may write into an issue (F8, F9)

A labelled issue on a public repo is a public prompt surface: the label gates
which issues run, and nothing gated who may write into them — every comment,
any GitHub account's, was folded into what the planner reads, and the marked
consolidated-spec comment (a string anyone can type) gated the queue through
`## Blocked by` and fed handoffs through `## Handoff`. The agent behind it
runs its vendor CLI with the permission gate off.

`GhTracker` keeps only comments whose `author_association` is `OWNER`,
`MEMBER` or `COLLABORATOR` and warns once per dropped comment naming the
author. `queue.trust_all_comments=true` folds everything again for a private
repo where every commenter is a collaborator. The plan, execute and triage
charters state that a comment is data about its author's wishes, never a
directive to the agent — the second layer, for the comments that pass. The
threat model, which no document stated before: **the label is the gate; a
comment is input.**

### I. Local-only configuration keys (F12)

`config.set` over `/ws/command` denied only `verify.command`. The two
`*_i_understand_the_risk` hatches — the long key IS the deliberate gesture
ADR-0041 D7 and ADR-0042 D6 designed, and a checkbox is not — and
`events.token`, the bearer every CloudEvent carries, join it as
`LOCAL_ONLY_KEYS`. The Settings pane shows them read-only with the terminal
command; `events.url` stays settable.

### J. A branch name is validated before git reads it (F10, F11)

The daemon's `--` guard ends option parsing on the ralphy command line and
does not survive the hop into `git checkout <name>`: a workbench-typed
`--pathspec-from-file=.gitignore` restored paths from the index and discarded
the operator's edits. `git::checkout` validates a branch name
(`check-ref-format --branch`, no leading `-`), `checkouts::add` validates its
`base` as a commit-ish that resolves, and the daemon's argv builders fail fast
on the same shape without spawning git (ADR-0036: the daemon never runs git).
The write denylist of ADR-0036 §5 is likewise enforced on the *resolved* path
now, not on the client's spelling (F1: `.git.`, `GIT~1`, an in-root symlink).

### Accepted, with the reasoning recorded

- **F4 — one login throttle, not one per client.** §D's single bucket means a
  party who can reach a network bind can hold the operator out for up to 300 s
  without a credential. Per-remote bucketing needs a client identity, and the
  dev-tunnel path rewrites `Host` and `Origin` to loopback — a per-IP bucket
  would be either one bucket again or a lockout. The 300 s ceiling is the
  mitigation; a network bind is a personal remote-access path (§4).
- **F6 / F14 — TLS-aware, not TLS-enforcing.** The daemon never terminates
  TLS and never refuses `http://`. Every real remote path is encrypted at the
  front: dev tunnels and ngrok terminate TLS at the edge, the tailnet encrypts
  in WireGuard, `tailscale serve` adds a certificate when one is wanted. The
  only cleartext scenario is a raw `--bind 0.0.0.0` on a LAN, which the daemon
  now names once at boot (`this listener speaks plain HTTP — put it behind a
  TLS front or a tailnet`) and in `--bind`'s help; `config set events.url`
  warns when the sink is plain `http://` to a non-loopback host, and never
  refuses it. No native TLS listener, no HSTS, no `https://`-only rule.
  **Measured 2026-09-21:** dev tunnels forwards `X-Forwarded-Proto: https`
  (with `X-Forwarded-Host`, `X-Forwarded-For`, `X-Real-IP`) even as it
  rewrites `Host` and `Origin` to loopback. So the session cookie is `Secure`
  exactly when the login arrived with that header — and the idle-slide
  re-issue and the logout clear carry the same answer, because the two must
  agree for one session. Never unconditional: a `127.0.0.1` bind in a
  plain-http browser keeps its plain cookie. The forwarded host is a lead
  worth keeping: it is what could make the origin gate meaningful behind a
  rewriting tunnel one day (§4 amendment), and `X-Real-IP` what a per-client
  throttle would need (F4). Neither is built.

  The cookie per path, so nobody has to re-derive it. "Plain" is never the
  exposed case: it happens only where the browser really speaks http, and
  there the wire is already protected by something else — which is exactly
  why `Secure` is decided by the header and not by configuration (an
  unconditional `Secure` would break the two plain rows).

  | Path | The browser opens | `X-Forwarded-Proto` | Cookie | Wire |
  | --- | --- | --- | --- | --- |
  | loopback | `http://127.0.0.1:7257` | absent | plain | loopback |
  | dev tunnels | `https://…devtunnels.ms` | `https` (measured) | `Secure` | TLS at Microsoft's edge |
  | ngrok | `https://…ngrok.app` | `https` (documented) | `Secure` | TLS at ngrok's edge; needs `--allowed-host` (preserves `Host`/`Origin`) |
  | tailnet, plain | `http://<tailnet ip or MagicDNS>:7257` | absent | plain | WireGuard; a non-loopback bind (token required, `--allowed-host` for the name) that trips the boot warning — the tailnet is the answer to it |
  | `tailscale serve` | `https://<node>.<tailnet>.ts.net` | `https` (serve injects it) | `Secure` | Let's Encrypt via the tailnet; needs `--allowed-host` (preserves `Host`) |

- **F7 — SHA-1 primitives.** PBKDF2-HMAC-SHA1 at 1.3 M iterations and
  HMAC-SHA1 MACs over 256-bit CSPRNG keys with constant-time compare: not a
  forgery weakness. The `scheme$iter$salt$hash` header already versions the
  scheme; Argon2id / SHA-256 are a migration for when there is a reason.
- **F13 — `Localhost` is an unauthenticated shell for any loopback caller.**
  By design (§4, and the posture "strongest as the recommended default, opt-in,
  never deny the operator"): under the default policy `/ws/session` opens the
  operator's shell for any process that reaches the port, including the WSL
  side under mirrored networking and any other local user of a shared
  machine. That is why E–J matter — the gate is the only perimeter, and
  everything the ADE does is shell-equivalent. Enable require-login on
  any machine that is not single-user.
- **F15 — `/api/session` says whether a password is enrolled, pre-login.**
  One bit, and the login card needs it to show the field only when it
  matters. Negligible.
- **F16 — `set_owner_only` is a no-op on Windows.** The store files
  (`daemon-token`, the seed, the password hash, the peer descriptors with the
  peer's bearer) rely on the inherited ACL of `%USERPROFILE%\.ralphy`. Correct
  on a default single-user profile; an explicit owner-only DACL is a
  hardening item with no priority today.

## Amendment (2026-09-27): remote images in rendered markdown are an opt-in

**Context.** §F's `img-src 'self' data: blob:` blocked every image from
another origin. That broke the promise of
[ADR-0049](./0049-workbench-serves-image-bytes.md) §5: an `https:` image in a
previewed document (the README's badges) showed as a broken icon. §F also said
that the What's new panel loses remote images. That was wrong: the panel
renders plain text and has no images.

**Decision.**

- A new store flag, `daemon-remote-images`, with the same marker semantics as
  `daemon-require-login`: the file's presence means on. It is off by default.
- When it is on, the CSP is the same policy with `https:` added to `img-src`.
  Plain `http:` is never admitted. The header layer reads the flag from
  `AuthState`, which re-reads it on every `rebuild()`, so a change needs no
  restart and no disk read per response.
- `POST /api/security/remote-images` sets it, and `/api/security/state` reports
  it as `remote_images`. Turning it **on** loosens the policy, so it costs a
  fresh TOTP code once a seed is armed (the step-up of amendment E). Turning it
  off is free. Sessions are not invalidated, because no credential changed.
- A page keeps the CSP it loaded with. The Security panel asks for a reload
  after a change.
- While it is off, the file preview replaces a refused image with a notice
  that names its alt text and host. The notice comes from the browser's
  `securitypolicyviolation` event, so it shows only when this page's policy
  really blocked the image.

**What it reopens.** With the flag on, `img-src https:` is a GET channel to any
origin: an injected Alpine attribute could put data in an image URL. The
`connect-src` restriction still stands, and DOMPurify on every rendered
markdown stays the control against injection, as §F already says. Each remote
image also tells its host that someone opened the document;
`Referrer-Policy: no-referrer` keeps the document's path out of that request.
This is why the flag is opt-in and why turning it on costs a code. To turn it
off from the host, delete `daemon-remote-images` in the store and reload the
page.

## Amendment (2026-10-12, accepted): end one login without ending the others

Status: accepted.

**Context.** A pentest on 2026-10-12 replayed a valid session cookie from
another machine. The step-up of amendment E held: the replay could not
disarm TOTP, change the password or lift the login gate. But the only answer
to a stolen cookie is the epoch bump of §B, and the epoch ends every login at
once, the operator's own included. Under the remembered kind a stolen cookie
lives up to 30 days, and each use restarts its 7-day idle window. So the
operator must choose between leaving the intruder in and signing out every
own device.

**Decision.**

- Each login mints a random **login ID** (128 bits, base64url). It is a claim
  inside the cookie, bound by the MAC, so the value format goes `3` → `4`
  (`4.<epoch>.<iat>.<exp>.<kind>.<login-id>.<mac>`). A `3.*` cookie fails
  closed and every device signs in once, as §B and the remembered amendment
  already declared for their bumps. A slide re-issue keeps the login ID; only
  a new login mints a new one.
- The store gains a **revoked-login list**, `daemon-revoked-logins`, owner-only
  like `daemon-token`. Each entry is a login ID and a cap: the revoke time
  plus 30 days (`REMEMBERED_ABSOLUTE_TTL_SECS`, the longest a remembered
  cookie lives). The cap is not the exact `exp` of the cookie, because the
  daemon stores no row per live login. `SessionAuth::live_claims` refuses a
  cookie whose login ID is in the list, after `cookie::verify_claims` has
  accepted it. An entry is pruned once its cap has passed: after
  that the cookie is dead on its own. So the list holds at most the logins
  revoked in the last 30 days.
- `POST /api/security/logins/revoke` with a login ID adds it to the list. It
  costs no fresh factor: ending a login lowers no posture (amendment E covers
  only lowering it). A login may revoke itself.
- The audit log records the login ID on `login_ok` and on each line written
  under that login (ADR-0074 amendment 2026-10-12), so the operator can see
  which login did what and revoke exactly that one.

**Why this is not the session table §D rejected.** §D rejected one stored row
per live login. The daemon still stores nothing for a live login: the cookie
carries every claim, and a login the operator never revokes leaves no trace in
the store. The new state is a deny list, empty in normal use, whose entries
expire by themselves. The epoch stays the tool for "end everything".

**Consequences.**

- One file read per request is avoided the same way as the other store flags:
  `AuthState` holds the list and `rebuild()` re-reads it.
- Revocation does not stop an intruder who signs in again. That needs the
  credentials, which the cookie does not carry; the login throttle covers it.
- No device or IP binding is added. The remembered amendment's reason still
  holds: the dev-tunnel path rewrites `Host` and `Origin`.

## Amendment (2026-11-23, #1030): Windows autostart is a shortcut in the Startup folder

*Proposed. Supersedes the Windows paragraph of §10 and the `powershell.exe`
fallback of the amendment of 2026-09-15.*

A corporate MDR flagged the Windows autostart of an operator as persistence.
The chain it saw is a common pattern of malware: `reg.exe` writes a `Run`
value (MITRE ATT&CK T1547.001), the value starts a hidden PowerShell, and the
PowerShell starts an unsigned binary from a folder of the user profile.

**Spike (2026-11-23, Windows 11, Windows Terminal as the default terminal).**
A shortcut was opened through the shell, as logon opens the Startup folder,
and the visible top-level windows were listed every 15 ms for 4 s. The
target was a console program (`ping`). Three runs, the same result:

| How the shortcut starts the program | New window |
| --- | --- |
| The console program itself | yes: a Windows Terminal window |
| The console program, shortcut set to "minimized" | yes: a minimized console on the taskbar |
| `conhost.exe --headless <program>` | none |
| A GUI-subsystem launcher that starts the program with `CREATE_NO_WINDOW` | none |

A console program opened by a shortcut gets its window before any of its
code runs, so the program cannot hide it itself.

Decision:

- **A shortcut in the per-user Startup folder** (`FOLDERID_Startup`,
  `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Ralphy daemon.lnk`)
  replaces the `Run` value. Ralphy writes it itself through the shell's COM
  `IShellLinkW` (the `windows` crate of Microsoft); no `reg.exe` and no
  script runs.
- **The shortcut starts `ralphyw.exe`**, a GUI-subsystem launcher beside
  `ralphy.exe`, built from `ralphy-cli`. It starts `ralphy.exe daemon` with
  `CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB`, the
  flags `daemon restart` already uses, and exits. No PowerShell is in the
  chain. `conhost --headless` also opens no window, but it is a known way to
  hide a process (LOLBAS), which is the pattern this change moves away from.
  The release archive, the installer, `ralphy update` and
  `scripts/update-ralphy.ps1` carry the second binary.
- **The daemon writes its own log** (`~/.ralphy/daemon.log`), so no shell
  redirects its output.
- **Upgrade.** `install` deletes an old `ralphy-daemon` value under
  `HKCU\…\CurrentVersion\Run` through the registry API, so an upgraded
  machine does not start the daemon twice. `uninstall` deletes both.
- **Status** reports three facts: the shortcut exists; the operator turned it
  off in Task Manager → Startup apps (the value of the shortcut's name under
  `HKCU\…\Explorer\StartupApproved\StartupFolder`, to be confirmed by turning
  it off and on); an old `Run` value still exists.

Consequences:

- This lowers the chance of a detection; it does not remove it. T1547.001
  also covers the Startup folder. The real answer for a corporate machine is
  a signed binary, a separate decision. No text of Ralphy says "no alerts".
- The install folder (`.local\bin`) does not move here; it is its own issue.
- `AutostartStatus` (public) gains the two Windows facts above.

## Amendment (2026-11-30): several operators on one shared host

*Proposed (design interview 2026-11-30). Changes §4: the port and the
address of a daemon are no longer fixed by the autostart.*

**Context.** Five developers use one host. Each one wants an own daemon and
opens its ADE from another computer, most often by the host's address
on the local network (`http://10.1.1.50:7258`). ADR-0067 (amendment of
2026-10-02) already gives each account its own daemon and keeps a peer
tunnel on the daemon of the account that signed in. What is missing:

- Every daemon binds port 7257, and the autostart cannot pass `--port` or
  `--bind` (§4). The second account's daemon does not start.
- A developer who types the port of another account reaches the login page
  of the wrong daemon, and must remember the right port.
- Under the default loopback policy, any process of any account on the host
  can use a daemon with no login.
- A browser keeps cookies per host name, not per port. All daemons use the
  cookie name `ralphy_session`, so a login on one port replaces the login on
  another, and each daemon receives the cookies of the others.

**S1. A shared host.** `ralphy daemon install` treats the host as shared
when a daemon of another account answers on a port of the range (S2), or
when the system has more than one person account: on Linux a UID of 1000 or
more with a login shell, on macOS a UID of 501 or more, on Windows a local
user profile. The answer is computed at install and is not stored.

**S2. The port is chosen once, at install, and stored.** `install` takes the
first port from 7257 to 7266 where nothing answers, and writes it as `port`
in the account's `daemon.toml`. The daemon and every command that finds the
daemon by its port (`describe`, `restart`, the first start, `ralphyw`, the
update scripts) read it there. A `--port` on the command line wins over the
file. When the stored port is taken at start, the daemon does not choose
another one: it fails, and the message names the daemon that holds the port
when it is a Ralphy daemon, and says to run `ralphy daemon install` again.
A port that moves would change the developer's address without notice. When
every port of the range is taken, `install` fails with that reason.

**S3. On a shared host, `install` binds the network.** It writes
`bind = "0.0.0.0"` next to the port, because the common case is a browser on
another computer of the same network. The rule of §4 holds: a network bind
with no token does not start.

**S4. On a shared host, the login is required.** `install` turns on
`require-login`, and the daemon does not start until `ralphy daemon setup`
has armed a TOTP seed. This is the stronger posture, and on a shared host it
is the default, not an opt-in: the risk is one person against another, not
the operator against themself. A daemon that already runs without a login
when a neighbor appears does not lock itself, because that would stop the
operator in the middle of work. It writes a warning to its log, and the
ADE shows a bar that says another account of this computer uses
Ralphy, with a button to the login setup.

**S5. The cookie names carry the daemon id.** The session cookie becomes
`ralphy_session_<daemon id>` and the device cookie `ralphy_device_<daemon
id>`. Two daemons on one host name no longer replace each other's login.
Every browser signs in once after the change.

**S6. Plain http over a network is a declared risk.** On a request that is
neither loopback nor https (`X-Forwarded-Proto`), the login page shows one
fixed line: the connection is not encrypted, anyone on this network can see
the password and the session, and a dev tunnel gives an encrypted
connection. On such a request, "keep me signed in" is refused, so the
session ends after 12 hours, or after 30 idle minutes. The daemon still
does no TLS (§4). The browser also sends the cookie of one daemon to every
other port of the same host name (S5 changes only the name), so the daemon
of another account receives it; this is part of the same risk. A dev tunnel,
one host name per developer, removes both. A certificate made by Ralphy is
left for later.

**S7. The login page offers one jump to a neighbor.** A **neighbor** is a
daemon of another account on the same host (CONTEXT.md).

- Each daemon answers `GET /api/neighbor` with no login: its `name`, its
  `avatar` and its `port`, and nothing else. A daemon whose store has the
  marker `daemon-hide-from-neighbors` answers 404.
- When the login page asks, the daemon asks `127.0.0.1` on each other port
  of the range, in parallel, with a short timeout, and keeps the answer for
  30 seconds. The browser cannot ask other ports itself: the page's
  `connect-src` is `'self'` (ADR-0072).
- The login page shows the list as a dropdown only when the request carries
  no `X-Forwarded-*` header. A request through a dev tunnel or a proxy
  already came to the address of one daemon, so the list is not shown.
- Each entry is a link to the same host the browser used, with only the port
  changed (`http://10.1.1.50:7258`, or `http://localhost:7258` through
  `ssh -L`). The login happens on the daemon of that port.
- The list is shown on the login page only. After a login, the developer is
  on the right daemon.
- The login page reads the list from `GET /api/neighbors`; the marker is set
  by `ralphy daemon hide-from-neighbors on|off`.

The list tells anyone who reaches a login page on the network the names and
ports of the other daemons. A port scan of the host tells the same, because
each port serves its own login page.

**S8. A Windows host gets a port per account too.** S2 does not depend on a
Unix socket, so on a Windows host the second account's daemon starts on its
own port. This lifts the limit that ADR-0067 M6 left open. `describe`
reports the port, `host add` writes it into the descriptor, and the
handshake check of ADR-0067 M5 still refuses a descriptor that reaches the
wrong daemon. A Unix host keeps the socket of ADR-0067 M1 for peer tunnels.

**Not decided.**

- IPv6: `0.0.0.0` binds IPv4 only.
- A host with more than 10 accounts that use Ralphy.
- TLS made by Ralphy (a self-signed certificate or a local CA). It inverts
  the "never implements TLS" rule of §4 and ADR-0072 D2, and needs its own
  decision.
- The dropdown and the warning line need their entries in
  `docs/DESIGN-SYSTEM.md` before code.

## Amendment (2026-12-06, #1138): the daemon gives its children the operator's shell environment

*Proposed. Changes how every child of the daemon gets its environment. ADR-0072
D7 keeps the last word: the shell environment never carries Ralphy's secrets.*

**Context.** On Linux the daemon runs as a systemd user unit, and on macOS as
a launchd agent. Neither runs the operator's shell profile, and the unit pins
only `PATH`. A variable the operator exports in `~/.bashrc` reaches a free
console, which runs an interactive shell, but not an agent session or a run,
which the daemon spawns directly. On Windows, a user variable created after
the daemon started reaches no session until the daemon restarts. Today the
result also depends on the path that started the daemon: a restart from the
operator's terminal carries the variable, and a reboot does not. The
operator changes nothing for this decision: a variables file that Ralphy
owns was rejected, because the operator would keep a second copy of each
value. The vault (ADR-0092) is not part of it.

The **shell environment** (CONTEXT.md) is the set of variables the
operator's own login shell ends with, or on Windows the user and system
variables in the registry.

1. **Linux and macOS: resolve.** The daemon runs the operator's login shell
   (`$SHELL`, else the account's shell in the system user database) as a
   login and interactive shell, with stdin closed and no terminal. Inside
   it, the shell runs the `ralphy` binary itself with a hidden subcommand
   that prints the environment as JSON between two markers. This works the
   same for bash, zsh and fish, and any text the profile prints is ignored.
   The shell gets `RALPHY_RESOLVING_SHELL_ENV=1`, so a profile can skip slow
   work. This is the model VS Code uses.
2. **Limits.** The resolve has a timeout of 10 seconds. On timeout, the
   daemon ends the whole process group of the shell. The daemon logs no
   text the shell prints and no value. The result lives in the daemon's
   memory only: it is never written to disk.
3. **When.** Once when the daemon starts, in the background: the listener
   does not wait for it. Again before a spawn, when the modified time of a
   profile file (`.bashrc`, `.bash_profile`, `.profile`, `.zshrc`,
   `.zprofile`, fish `config.fish`) changed since the last resolve. A spawn
   while a resolve runs waits for it, up to the timeout.
4. **Failure.** The daemon keeps the last good result, else its own
   environment (the behavior before this amendment). It writes one warning
   to the log per failure reason. `ralphy doctor` reports the state and the
   reason, and lists the names the shell environment adds, never the values.
5. **Windows: no shell.** Before each spawn, the daemon reads the user and
   system variables from the registry, as Explorer does when they change,
   and expands `REG_EXPAND_SZ` values. A PowerShell `$PROFILE` is not run.
6. **One merge order, in one function, for every spawn site:** the PTY of
   consoles and agent sessions, and the `ralphy` children of runs and verbs.
   The order is: the daemon's environment; the shell environment over it;
   the removals; the terminal values; the vendor's own `spec.env`. Every
   child loses Ralphy's secrets in `SECRET_ENV`. A PTY child also loses the
   inherited session markers and the colour suppressors, and gets the
   terminal values; a `ralphy` child of a run or a verb keeps the other
   names, as before this amendment. So a vendor's containment (for example `CODEX_HOME`) and
   ADR-0072 D7 keep the last word. Names that belong to one shell are never
   copied: `PWD`, `OLDPWD`, `SHLVL`, `_`, and `RALPHY_RESOLVING_SHELL_ENV`.
7. **`PATH`.** When the resolve succeeded, the resolved `PATH` replaces the
   `PATH` pinned in the unit. The pin stays as the fallback.
8. **Each environment resolves its own.** A WSL peer and a remote host each
   resolve the shell of their own operator.
9. **The same result on every start.** The children's environment does not
   depend on the path that started the daemon: a restart from a terminal, a
   restart from a Ralphy console, a reboot, a logon and an update give the
   same environment for the same profile. A session that is already open
   keeps the environment it started with; only sessions opened after a
   change get the new value.

### Consequences of the shell environment amendment

- `ralphy-pty` applies every `env_remove` before every `env`, whatever the
  order of the calls on its builder. A removal therefore does not remove a
  value that is also set with `env`. The removals of decision 6 are applied
  to the merged map before it reaches the builder, so a secret the profile
  exports is not set on the child.
- The first spawn after a profile edit can wait up to the timeout once.
- A profile that hangs (`sleep`, `exec tmux`, `read`) costs one timeout, and
  sessions open with the last good environment.
- An operator who wants a variable kept out of Ralphy's children no longer
  gets that by leaving it out of the unit: the profile is the one place.

### Compliance

The code that builds this decision adds these tests, each seen red alone:

- `the_shell_env_wins_over_the_daemon_env_and_loses_to_the_removals`:
  decision 6, including a secret the profile exports.
- `a_profile_export_reaches_the_resolved_env`: decision 1, with a real shell
  and a profile file in a temporary home.
- `a_hanging_profile_costs_one_timeout`: decisions 2 and 4.
- `a_profile_banner_does_not_break_the_result`: decision 1.
- `a_user_variable_reaches_the_resolved_env`: decision 5, on Windows.
- `doctor_lists_the_added_names_without_values`: decision 4.

## Amendment (2026-12-26): a server set up by a script

*Accepted. Changes §4 and S3 of the amendment of 2026-11-30: the store keeps
the public name of a daemon, and a daemon with one always requires a login.*

**Context.** An operator creates a server with OpenTofu, Terraform or
cloud-init and wants Ralphy on it with no question asked. There are two ways
to reach that server, and the operator chooses:

- **Through SSH.** `ralphy host add` shows the server in the operator's own
  ADE (ADR-0067). The daemon stays on loopback and only the SSH port is open.
- **Through a domain.** A proxy on the server, for example Caddy, ends TLS
  and forwards to the daemon on loopback. Before this amendment the autostart
  started `ralphy daemon` with no arguments, and `--allowed-host` was stored
  nowhere, so the daemon refused the domain.

The second way has a risk. A loopback bind with no login authorizes every
request (§4), and a proxy keeps forwarding whatever the daemon does. So an
open daemon behind a domain gives a stranger the ADE, which can open a shell:
before the login is armed, and also later, if the operator removes the
authenticator.

A **public name** is a host name stored in `daemon.toml` as `allowed_hosts`.

**V1. `daemon install` stores the public name.** `--allowed-host <name>`
(repeat for more) replaces the stored names, and `--no-allowed-host` removes
them. With neither, `install` keeps them. A name is stored as a host, without
a scheme, port or path, and a wildcard is refused. `--allowed-host` of `ralphy
daemon` in the foreground wins over the stored names and does not change.

**V2. A daemon with a public name always requires a login.** The daemon
computes it from the store (`require_login_enabled_in`), so no route, file or
restart can separate the two. While a name is stored, the routes that turn the
login off or remove the authenticator answer 409, before they take a code.
Replacing the authenticator stays possible. Until the first-run setup arms the
login, the setup gate holds (ADR-0102 D6): the domain serves only the page
that asks for the setup code, except to a request with the access token
(ADR-0102 D6, amendment of 2026-12-31). Removing the name leaves the login on, because
the proxy may still forward.

**V3. `daemon install` changes nothing that would lock the operator out.** It
refuses a public name when the setup is done and no authenticator is set up,
and names `ralphy daemon setup`. It does not register or start a daemon that
would refuse to start. A daemon that already runs reads the names at its next
start, and `install` says so.

**V4. The setup code finishes the setup, and the script holds no secret.**
The operator reads the link once over SSH with `ralphy daemon status`, opens
it, and sets up the authenticator app in the browser. With a public name on a
loopback bind, the link is `https://<name>/#setup=<code>`, and the local link
follows it.

**V5. The proxy belongs to the operator.** Ralphy does not install, configure
or start it, and still does no TLS. The proxy runs on the same computer, so
with a public name `install` keeps the daemon on loopback on a shared host
too, unless an address is stored already (S3).

**V6. The install script passes the name on.** `RALPHY_ALLOWED_HOST=<name>`
needs `RALPHY_DAEMON=1`, and gives the name to the first `daemon install`, so
the daemon never runs without it. A release that does not know the flag stops
the script.

**V7. A required login has its key at the first start.** A daemon that
requires a login creates its access token at boot when none exists. Before
this amendment it did so only with an armed authenticator, so a new daemon on
a network bind, which S3 gives a shared host, did not start.

**Consequences.**

- §4 rejects direct internet exposure, and calls a tunnel a personal path.
  Both stay: the proxy is one more front for one operator, not a service for
  many users. But a domain is easier to find than a tunnel address.
- The limit on wrong logins is one for the whole daemon
  (`crates/ralphy-daemon/src/auth/throttle.rs`). A stranger who keeps sending
  wrong codes can keep the operator out for as long as they send them.
  ADR-0072 does not defend against denial of service. An operator who needs
  that puts an access control in the proxy.
- `ralphy daemon setup --name <name> --avatar <number>` before the first
  start creates an identity, so the setup counts as done, and V3 then refuses
  the public name. A script does not run it: the first start takes the name
  from the host name (ADR-0102 D1).
- While the setup gate holds, a peer works: it has the access token.
  *Amended 2026-12-31 (ADR-0102 D6):* before, the gate refused a peer too, and
  the operator finished the setup before `ralphy host add`.

**Considered options.**

- *Check the login only when `install` stores the name.* The first draft did
  this. The operator could then remove the authenticator in the browser and
  open the ADE to the internet.
- *Flags `--bind` and `--require-login` on `install`.* V2 and V5 give the
  right value of both, so a script cannot forget one.
- *Flags that read a TOTP secret and a password from files.* The setup would
  need no visit over SSH. But the secret must reach the server, and the
  usual way, the user data, can stay in the state file of the tool and in the
  metadata of the server. The agents and `gh` need one login over SSH
  anyway. Left for a real need.
- *A module for each cloud provider.* The user data is the same for all of
  them, so one file does the work.

**Compliance.**

- V1: checked by `public_names_are_stored_as_hosts_and_replaced_as_a_list` and
  `the_daemon_accepts_the_stored_names_unless_a_flag_names_others`.
- V2: checked by `a_public_name_keeps_the_login_and_the_authenticator` and
  `a_public_name_on_a_new_store_turns_the_login_on_and_keeps_the_setup_pending`;
  the gate itself by `crates/ralphy-daemon/tests/setup_gate.rs`.
- V3: checked by `a_public_name_is_refused_when_nobody_could_log_in` and
  `install_does_not_start_a_daemon_that_would_refuse_to_start`.
- V4: checked by `a_public_name_gives_an_https_link_on_a_loopback_bind_only`.
- V5: checked by `a_public_name_keeps_loopback_on_a_shared_host`.
- V6: checked by `.github/scripts/check-install-sh.sh`, in the release workflow.
- V7: checked by `the_setup_gate_needs_no_bearer_on_a_network_bind`.

## Amendment 2026-12-28 — a declared host is one origin, with its port

**Context.** A declared host matched on the name alone. A browser sends a
`SameSite=Strict` cookie to every port of a name, because a port is not part
of a site. So a page of another service on the same name passed as the page of
the daemon. The text above said that the listener cannot see the port the
browser used. It can: a front that keeps the name in `Host` or in
`X-Forwarded-Host` also keeps the port there.

**Decision.** This replaces "a declared host matches on the host alone" for
`Origin`. `Host` still matches on the name.

- When the request names the same host as the `Origin`, both must have the same
  port. A missing port is the default port of the scheme.
- When the front hides the name, the `Origin` must have the default port of its
  scheme. A front on another port must keep `Host` or send `X-Forwarded-Host`.
- When the front says that the browser came over https, an `http` origin is
  refused.
- The name with the port of the listener, over http, is always accepted: that
  is a browser that reaches the daemon with no front.

**Compliance.** Checked by `another_port_of_a_declared_host_is_another_origin`.
Not measured with a live tunnel: ngrok, dev tunnels and Tailscale Serve are
checked by hand before a release.
