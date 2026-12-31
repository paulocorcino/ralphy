# CloudEvents HTTP event sink: the run as a remotely observable stream

Status: accepted (design interview 2026-07-03; implemented).

Amended by ADR-0109 (proposed): the events tokens leave `events.toml` for one sealed file of the store.

Amended 2026-12-31: §10, a saved token goes only to the server it was saved for.

_Amended by ADR-0024 (2026-07-06): the ring/worker/Layer/handle this ADR describes
as mirroring the Telegram notifier (ADR-0007) is now a single shared
`crate::delivery` spine, with the sink expressed as a `DeliveryEngine` fold over it.
The wire shape and delivery semantics below are unchanged; only the code shared._

Ralphy's observability already has a load-bearing shape: the core and the
adapters emit structured `tracing` events with stable messages and typed
fields, and every consumer is a `tracing_subscriber::Layer` folding that same
stream — the console presenter (ADR-0006), the `ralphy.log` file, and the
Telegram notifier (ADR-0007). The canonical decoder
([runstate.rs](../../crates/ralphy-cli/src/runstate.rs), `event_to_runevent`)
proves the point: the event bus is a _contract_, unit-tested per message, not
an accident of logging.

What is missing is a consumer that lives **outside the operator's machine**.
The motivating scenario is a web platform that follows runs live across
several developers' machines — multiple Ralphy processes, possibly concurrent
on one host — and that collects backlog/issue information _through Ralphy_,
never holding a GitHub token of its own. Ralphy is the bus; the platform is a
subscriber.

## Rejected alternatives

- **OTLP / OpenTelemetry export.** Instant Grafana/Datadog compatibility, but
  it drags in the `opentelemetry` SDK stack and presumes a collector as the
  destination, where the requirement is "POST JSON to a URL I configure". Too
  heavy for the need; revisitable later since the sink is just another Layer.
- **A bespoke NDJSON format.** Simplest possible, but the requirement is an
  established interchange format any tool can ingest without a custom parser.
- **Synchronous POST in the run path.** A slow endpoint would degrade an
  unattended overnight run — the one thing observability must never do.
- **Disk spool + replay (at-least-once).** Nothing in run telemetry justifies
  the extra state, dedup burden and replay code. Losing events is acceptable;
  losing the run is not.
- **Replacing the console presenter ("instead of stdout").** The sink is
  additive. Sinks are independent Layers by ADR-0006/0007 design; console,
  log file and Telegram are untouched.
- **A resident daemon that polls GitHub and pushes snapshots without a run.**
  Real, but deferred: it would turn a run-scoped CLI into a long-lived
  service. The design must not block it — a future daemon is just a periodic
  invoker of the same emission paths (see ADR-0020's `--push`).

## Decision

### 1. A fourth sink, CloudEvents 1.0 over HTTP

A new `tracing_subscriber::Layer` in the CLI, active only when an events URL
is configured. It decodes the bus through the same canonical decoder the
Telegram notifier uses and serializes each `RunEvent` as a **CloudEvents 1.0**
structured-mode JSON envelope (`Content-Type: application/cloudevents+json`),
POSTed to the configured URL. Event types live under the `dev.ralphy.*`
namespace; the full catalog, envelope and payload schemas are the living
contract in [docs/events.md](../events.md) — this ADR records the decisions,
that document records the shapes.

### 2. Delivery: asynchronous, best-effort, at-most-once

Events flow through a bounded in-memory queue (~1000) into a background
sender task. Transient failures (5xx, timeout, network) retry with short
backoff (~3 attempts, mirroring the posture of `gh_output`'s transient-retry
wrapper in [github.rs](../../crates/ralphy-core/src/github.rs)); 4xx is a
configuration error and drops immediately. On exhaustion or queue overflow
the event is dropped and a **single** warning reaches `ralphy.log` — emitted
_outside_ the bus the sink consumes, so a failing endpoint can never feed
itself `run.notice` events in a loop. The run never waits on the sink. Consumers get
at-most-once delivery and must treat the stream as lossy: the heartbeat (§4)
and the CloudEvents `id` give them liveness and dedup.

### 3. Emitter identity: every event says who, where, which process

Multiple developers running multiple Ralphy processes on multiple OSes send
similar-looking events. PID alone cannot key anything (recycled by the OS,
repeated across hosts), so the **primary key is `runid`**: a ULID minted at
process start, unique without coordination. Everything else is attribution
and diagnostics. Because CloudEvents restricts extension attributes to simple
types, `runid` is the envelope's **only** extension (filterable without
parsing payloads), and the rest groups under a reserved `emitter` object
inside every event's `data`, keeping the header clean: `version` (binary —
which schema vintage is talking), `user` (`git config user.email` —
attribution to a person, zero new config), `host`, `os`, `pid` (find the
process among concurrent Ralphys on one host), `ip` (**public egress IP**,
best-effort — probed at run start, LAN-IP/`0.0.0.0` fallback; see the #96
amendment below — never a key), `tz` (local timezone; the envelope
`time` is always UTC per RFC 3339, and the offset reconstructs local time).
The exact field table lives in [docs/events.md](../events.md).

### 4. Three new emissions the bus does not have today

The decoder consumes no run-boundary events — the Telegram notifier infers
them from Layer lifecycle. A remote consumer cannot. The runner therefore
gains stable events for **`run started`** (repo, queue labels, agent, branch
mode, deadline) and **`run finished`** (outcome, per-issue totals), and the
sink emits a **heartbeat** (~30s) carrying a compact `RunState` summary —
current phase, active issue, queue progress, token totals — so the platform
renders "now" without folding perfectly, and declares a run dead by heartbeat
silence rather than by guessing. The heartbeat keeps beating through
usage-limit sleeps (phase `sleeping`), so an hours-long ADR-0003 sleep is
never mistaken for a dead run; `run.finished` is emitted only on clean
termination — a crash or kill is _detected_ by silence, never reported.

### 5. Configuration: global store, keyed per repo

`events.url` and `events.token` live together in a **global** store
(`~/.ralphy/events.toml`), holding one entry per repo — the same
global-but-repo-keyed shape the usage ledger already uses
(`~/.ralphy/usage/<project-id>.jsonl`, ADR-0008) and the Telegram precedent
of credentials in a global TOML. Nothing lands in `.ralphy/settings.json`:
the scratch dir is where the **unattended coding agent works**, and a secret
readable there is a secret one prompt-injected issue away from exfiltration.
Two reinforcements follow: the sink reads the token at boot and Ralphy
**strips** `RALPHY_EVENTS_TOKEN` from the environment of every child it
spawns (adapters never see it), and the env var remains as a per-run override
(CI, rotation) with precedence env > global entry > unauthenticated.

The operator UX is unchanged: `ralphy config set events.url …` /
`events.token …`, run inside a repo, write that repo's entry in the global
store. An absent entry disables the sink entirely, and non-users pay
nothing.

### 6. Depth: lifecycle, not firehose

The sink emits the full `RunEvent` contract plus the three new emissions —
roughly 20–40 events per issue: queue, per-issue phase transitions with token
breakdowns and models, every skip with its reason and parking label
(ADR-0016), usage-limit sleeps, knowledge consolidation, warnings. It does
**not** emit agent tool-calls, PTY output or any transcript/code content:
payloads carry metadata about the work, never the work itself — both a volume
and a secret-hygiene boundary. A finer debug level can grow later as a
`settings.json` knob without breaking the contract (additive evolution,
[docs/events.md](../events.md)).

### 7. Amendment (#96): normalized `data`, richer boundaries, plan visibility

A follow-up normalization (issue #96) hardens the `data` payloads for the
early-platform window, keeping `runid` the **only** envelope extension:

- **Reserved `data` blocks.** Alongside `emitter`, every event carries
  `data.git` (`{repository, branch}` — the slug plus the operating run branch,
  constant per run, resolved _before_ the ctx is built). Subject-scoped events
  (`issue.*`, `plan.*`) carry `data.issue` (`{number, title}`); every event
  except `run.finished` carries `data.agent` (`{name, model, effort}` — the
  current phase's agent, exec-agent default, `null` before a phase). These live
  in `data`, never as envelope extensions.
- **`run.started` reshape.** The base branch moves from `data.branch` to
  `data.base`; the exec agent is now `data.agent.name` (the scalar `agent` is
  dropped, `plan_agent` kept); a light `data.queue` = `[{number, title}]` scope
  list is seeded from the preceding `queue.built`.
- **`run.finished` rollup.** Adds `data.issues` = `[{number, title, status,
  kind?, review_only?}]` (granular terminal `status`; `kind` only on a skip;
  `review_only` is the count of the issue's acceptance-ledger lines that closed
  `[review-only]`, present only when non-zero — attention debt on a _delivered_
  issue) beside the scalar counts. The rollup lists only issues that entered the run.
- **`run.heartbeat.issue`** becomes `{number, title}` | `null` (was a bare
  number) — a deliberate breaking normalization (no consumer grandfathered).
- **Public egress IP.** `emitter.ip` is probed at run start (checkip.* →
  Cloudflare trace, ~2s each) with a LAN-IP/`0.0.0.0` fallback; best-effort,
  never blocks the run, only when the sink is constructed.
- **Plan visibility.** `plan.written` gains `data.steps` = `[{text, status}]`;
  a new `plan.step` fires once per checkbox transition (`checked`/`noticed`,
  identity = normalized text) from an mtime poll of the active plan inside the
  sink worker; `plan.opened`/`plan.closed` carry the raw `plan.md` at the
  plan-write and issue-close points (issue-scoped).

### 8. Amendment: `issue.skipped.blocked_by`

`issue.skipped` gains `data.blocked_by` = `[u64]` — the still-open issue
number(s) that gated a `blocked_by` skip, so a consumer can name _which_ issue
held the skip (`skipped (blocked by #139)`) rather than only that it was
blocked. The `run.finished` per-issue rollup carries the same field on its
`skipped` entries (`{…, kind, blocked_by[]}`). The list is empty for the other
skip kinds. Purely **additive** — no existing field changes, `runid` stays the
only extension — so a consumer that ignores it is unaffected.

### 9. Amendment (#222): the run's borders emit

A run that does no work used to return from the CLI orchestrator without ever
reaching the bus: an empty queue and an `--if-idle` deferral both printed a
console notice and exited. Two silent borders, invisible to every sink. Both now
emit, **additively**:

- **`dev.ralphy.run.skipped`** — a new run-scoped type (no `subject`), `data` =
  `{reason}`, the operator-facing deferral sentence. Emitted on the `--if-idle`
  path, which keeps its early decision (no `gh` queue fetch on a deferral) and its
  clean exit 0. `data.git.branch` is the branch the repo is actually on — the run
  never cut one.
- **`no_work`** — a new value of `run.finished.outcome`. An empty queue emits the
  FULL triad in this order: `queue.built` with `count: 0` → `run.started` →
  `run.finished` with `outcome: "no_work"` and every count at `0`. It is emitted
  by a dedicated CLI emitter, not by the `QueueReport` path, so an empty run never
  triggers the end-of-run knowledge consolidation.

Both borders emit AFTER the delivery workers start and BEFORE their `shutdown()`,
so the buffered ring is drained rather than discarded — the invariant that makes
the emission observable at all. The console notices for both borders are now
FOLDED from these events rather than printed imperatively.

The human-readable queue scope phrase the empty-queue notice needs (`labels
[AFK]`, `issue #7`) rides `queue built` as a **log-only** `scope` field: decoded
onto `RunEvent::QueueBuilt.scope`, deliberately NOT mapped into the
`dev.ralphy.queue.built` envelope. The wire format is unchanged.

### 10. Amendment (2026-12-31): a saved token belongs to one server

**The problem.** The ADE can change `events.url`, and the token of the repo
stays. So a person with an ADE session, but not the token, can enter the
address of their own server. The next run then sends the saved token there.
This holds for a project of a peer too: the change is relayed, the peer saves
it, and the runs of the peer send the token of that other machine.

**The facts that do not change.** A run sends its own events, from the machine
it runs on. The URL and the token are saved on that machine, per project. The
same project on two machines has two separate configurations. The main daemon
is not in the path.

**The rule.** `events.url` stays editable in the ADE, and a saved token is
never sent to another server. The _server_ of a URL is its scheme, host and
port, with the default port filled in and the host in lower case.

- **E1.** Saving an `events.url` with another server removes the saved token of
  that project. Another path or query on the same server keeps it.
- **E2.** `config unset events.url` removes the saved token too. Without this,
  an unset followed by a set would go around E1.
- **E3.** `config set events.token` is refused when the project has no
  `events.url`. A token that an older version saved with no URL is removed when
  the first URL is saved.
- **E4.** `events.url` must be a valid `http` or `https` URL with a host.
  Any other value is refused and changes nothing. Plain `http` stays allowed,
  with the warning that exists today.
- **E5.** The change of the URL and the removal of the token are one update of
  the store. If the update fails, no run may find the new URL with the old
  token.
- **E6.** The sink never sends the token to the target of a redirect.
- **E7.** The rule is in the CLI, the one writer of the store. So it holds the
  same in the terminal, in the ADE, and on a peer that runs this version.
- **E8.** `RALPHY_EVENTS_TOKEN` does not change. It is given by whoever starts
  the run, it is not saved, and it goes to the URL that is saved.

**What the ADE shows.** The events settings name the machine that sends. When a
token is saved and the server changes, the page asks first: "The saved token
will be removed." It says the command that saves a new token, and on which
machine to run it.

**What this does not protect.**

- The events themselves. After a change of the URL, the data of the next runs
  (project, branch, issue titles, plans, the email of git) goes to the new
  server. ADR-0072 D1 accepts this.
- A peer with an older version. It keeps the old behavior until it is updated.
  The page says so when the token is still there after the change.
- An older version on the same computer, and a hand edit of `events.toml`. The
  store does not record the server of a token, so they can leave an old token
  with a new URL.
- An operator who saves the token again after another person changed the URL.
  `config set events.token` names the server that will get it, so the operator
  can see the change.
- A person who opens a console from the ADE. They act as the operator and can
  read what the operator can read (ADR-0072 D1).
- `RALPHY_EVENTS_TOKEN`, when it is set in the environment of the daemon: it
  follows a changed URL.

**Rejected.**

- _`events.url` only in the terminal._ It closes the same hole and the data
  one too, but each change then needs a terminal on each peer.
- _Every event goes through the main daemon, as the Telegram messages do._ A
  run on a peer would need the main daemon to be running, and the token would
  have to move between machines.
- _Ask for a login factor when the server changes._ It protects nothing when
  no factor is set, which is the default, and the terminal does not ask.

## Consequences

- The platform can be built against [docs/events.md](../events.md) alone:
  fold events by `runid` exactly as the Telegram notifier folds `RunEvent`,
  dedup by `id`, group by `emitter.user`/`emitter.host`, detect death by
  heartbeat gap.
- An HTTP client dependency enters the CLI crate for the first time (choice
  of crate is a code-stage decision; the workspace has none today).
- The runner's stable-message contract grows two messages (`run started`,
  `run finished`); `event_to_runevent` and its per-event tests grow with it.
- Event payloads are additive-only from the first release; removing or
  renaming a field is a breaking change requiring a new event type or a
  versioned type name (rules in [docs/events.md](../events.md)).
- The deferred daemon mode and the ADR-0020 `--push` snapshot both reuse this
  sink unchanged — emission paths, identity and delivery semantics are shared.
- After a change of the server, the operator saves the token again. Until then
  the events go with no token, and a server that needs one refuses them. The
  run does not stop.

## Compliance

This section covers §10.

- E1, E2, E3, E4: tests of the store and of `config set` and `config unset` in
  `ralphy-cli`.
- E5: a test in which the save of the store fails.
- E6: a test with a local server that answers with a redirect.
- E7: a test of a peer that gets a new URL from the main daemon.
- E8: a test with the variable set and a changed URL.
