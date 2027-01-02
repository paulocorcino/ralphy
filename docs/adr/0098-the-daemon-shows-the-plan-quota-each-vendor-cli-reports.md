# The daemon shows the plan quota each vendor CLI reports

Status: proposed
Kind: structural
Protects: observability and cost, security

Amended by ADR-0114 (proposed: D22, Grok Build replaces Cursor and has a
read-out, `grok usage --json`).

## Context

The operator picks an agent in the **Consoles** menu and cannot see how much
of that vendor's plan is left. The ledger and the **usage scan** count
**tokens**. A count of tokens has no limit to compare it with, so it cannot
give a percentage.

Some vendor CLIs report the percentage themselves. Measured on 2026-11-29.
No command below spent model tokens, except where the text says so.

| Vendor | Read-out | Windows | WSL |
| --- | --- | --- | --- |
| Claude Code 2.1.332 | `claude -p "/usage"`, with the flags of D11 | works, 2.2 s | works, 8.3 s |
| Codex 0.169.0, 0.170.0 | `codex app-server`, `account/rateLimits/read` | works, 1.0 s | works, 7.4 s |
| Antigravity 1.5.20, 1.5.17 | `agy -p /quota --output-format json` | works, 3.3 to 3.6 s | works, 5.5 s |
| Copilot 1.0.91 | `copilot --headless --stdio`, `account.getQuota` | works, 2.2 to 2.6 s | answers with no quota entry; cause not checked |

Facts about those read-outs:

- **Claude.** The reply is text inside JSON. With a subscription it had one
  line for each weekly limit (all models, and one model), each with a used
  percentage and a reset time. No line for the 5-hour window appeared on
  either host, so its format is not known. The reply also holds local paths
  and statistics. In the Windows run, the only file under `~/.claude` that
  changed and was not a session transcript of another process was one file
  in `plugins/store/`; `~/.claude.json` did not change. Anthropic documents
  that the Agent SDK returns the `/usage` report when it is sent as a prompt.
  It does not document the text format.
- **Claude, one wrong call.** A test from Git Bash turned the argument
  `/usage` into a file path. Claude Code took it as a request and called the
  model: 3 turns, about 28,000 new cached tokens, 0.0066 USD at list price.
  A command that the CLI does not know is a paid prompt.
- **Codex.** Each window has `usedPercent`, `windowDurationMins` (300 and
  10080) and `resetsAt`. The reply also holds an account id. The session
  files hold the same numbers, but only from the last session.
- **Antigravity.** Buckets have a window (`5h`, `weekly`) and a
  `remaining_fraction`, in groups of models. A bucket that is not used can
  carry a reset time of 1970, or one that moves between two reads.
- **Copilot.** The entries are `chat`, `completions` and
  `premium_interactions`, each with `hasQuota`, `isUnlimitedEntitlement`,
  `remainingPercentage` and `resetDate`. On the tested account
  `premium_interactions` had `hasQuota: false`, a limit of 0 and 0 % left,
  and the three had `tokenBasedBilling: true`. With no use, each reset time
  was the time of the call.
- **Kimi, Cursor, OpenCode.** No working read-out was shown. Kimi had no
  valid login. Cursor has no command for it. OpenCode answered for its own
  plan only, and was not signed in to it.

Orca, a desktop app that shows the same numbers, was read at commit
`bf356f4f`. Most of its reads call a vendor API with a token or a cookie read
from disk. Its code records that one endpoint answered a lapsed token with
`429` blocks of one hour.

A request from one daemon to a **peer daemon** waits 2 s (`PEER_TIMEOUT`,
`crates/ralphy-daemon/src/peer/client.rs`). Several read-outs are slower.

## Decision

### Who reads and who owns

**D1.** A **plan quota** is read by the daemon of the environment where the
vendor CLI is installed. It describes the account that CLI is logged in to
there. A daemon never shows its own reading for a project of a peer.

**D2.** The code that runs a vendor's read-out and parses its reply is in
that vendor's adapter crate. The daemon links no adapter, so it gets a
reading by running a `ralphy` subcommand that prints a vendor-neutral JSON
(ADR-0032). The daemon owns the schedule, the last **quota reading** and the
route.

**D3.** The vendor CLI uses its own login. Ralphy reads a credential file or
key store only for a vendor whose CLI offers no read-out. Then Ralphy only
reads it: it never refreshes or writes a token, sends it only to that vendor,
and never puts it in a log, on disk, in a reply or on a peer. After a
rejected or lapsed token, it sends nothing until the credential changes.
This version reads no credential.

### When to read

**D4.** A daemon reads a quota only while there is interest: a visible
ADE asked for it in the last 2 minutes, or a console of that agent
runs on that daemon.

**D5.** With interest, a daemon reads each agent every 15 minutes. When
interest returns and the last reading is more than 5 minutes old, it reads at
once. At most one read-out per agent runs at a time. After a failure the
wait before the next read grows.

**D6.** While the ADE is visible and a project is open, the page asks
its daemon every 60 s. The daemon asks only the daemon that holds the open
project. Each daemon answers its own readings on a `?local=1` form. The
answer is the stored reading and never waits for a read-out. The request is
the interest signal of D4. An answer can say that a read is running, and then
the page asks again after a few seconds.

**D7.** A peer that does not answer, or has no such route, gives no reading.

### How long a reading is good

**D8.** A reading is shown for 45 minutes after it was taken, for every
agent. A window whose reset time has passed is dropped. It is never shown as
0 %.

**D9.** The last reading of each agent is stored on disk in the daemon store:
percentages, reset times, window or group names, and the time of the reading.
It holds no token, account id or e-mail. The time of the reading is kept
across a restart. A file that cannot be read is ignored.

**D10.** A reply that Ralphy cannot parse gives no new reading. Ralphy does
not guess a value. The last reading stays under D8. The page shows no reason;
the daemon log has it, without the reply of the CLI.

### The Claude read-out

**D11.** The Claude read-out runs with no shell, in an empty folder that the
daemon owns, outside every project, with these arguments:

```text
-p /usage --safe-mode --model haiku --tools "" --strict-mcp-config
--max-turns 1 --max-budget-usd 0.01 --no-session-persistence
--output-format json
```

`--safe-mode` turns off `CLAUDE.md`, memory, hooks, plugins and MCP servers
of the operator, and keeps the login. Managed policy still applies. `--bare`
is not used, because it does not read the subscription login. `--max-turns`
is accepted by 2.1.332 and is not in its `--help`.

**D12.** The Claude read-out is **locked** when a reply is not marked
`local_command: "usage"`, or reports a turn, a token or a cost. A locked
read-out does not run again until the version of the CLI changes. The lock
is stored on disk. The flags of D11 limit what one wrong call costs; the
lock stops it from repeating. A reply that cannot be read, or that does not
arrive in time, is a failure that waits (D5), not a lock (amendment of
2026-12-22).

**D13.** Ralphy installs no `statusLine` for this feature, and changes
nothing on the screen of a Claude console.

**D14.** From the reply, Ralphy keeps only the limit lines. It stores and
logs nothing else from it.

### Which number the ring shows

**D15.** The ring shows the weekly percentage that is used. An agent with no
weekly window shows its longest window. An agent with no quota shows no ring.
With several weekly limits (Claude has one for all models and one per model;
Antigravity has one per group of models), the ring shows the highest.

**D16.** When the 5-hour window of the limit on the ring is full, the ring is
red and has a small clock at its corner. The number stays the weekly one. A
full 5-hour window of another group appears only in the details. Claude gets
no such mark until a real reply with its 5-hour window is recorded.

**D17.** A window is known by its length or its name in the reply, never by
its position in a list.

**D18.** No reset time is shown for a limit that has no use, and none for a
reset time that is not later than the time of the call.

For Copilot, the ring shows the most used entry among those with
`isUnlimitedEntitlement: false` and `entitlementRequests` above 0, and the
details list the entries. `hasQuota` is not read: it is `false` both for an
entry the plan does not include and for one that is used up (read
2026-12-20: `chat` at 200 of 200 had `hasQuota: false`). With no such
entry, Copilot has no ring. The rule does not show which entry the CLI consumes: GitHub's documentation says that Copilot CLI
uses AI credits, and that premium requests apply only to old annual Pro and
Pro+ plans
(<https://docs.github.com/en/copilot/concepts/agents/about-copilot-cli>,
<https://docs.github.com/en/copilot/concepts/billing/copilot-requests>, read
2026-11-29). It does not say which entry of `account.getQuota` holds the AI
credits.

### What the operator sees

**D19.** In the **Consoles** menu, each row has the name, the shortcut digit,
then the ring and a `›` mark. The ring is small and thin, with the number in
its center, without `%`. With no reading to show, a grey empty ring has `-`
in its center. A row of an agent with no quota leaves the space empty, so the
digits stay aligned. The row has no label for the window.

**D20.** The ring and the `›` are one button that opens the details. The rest
of the row opens a console, as before. The details list each limit and group,
the used percentage, the reset time and the age of the reading. Every agent
with a quota has the button, also when the ring shows `-`. Nothing is shown
only in a tooltip. Where there is no room beside the menu, the details open
below the row. The details use only what the page already has.

**D21.** The reading is on by default. Each daemon has one setting that turns
it off. With it off, the daemon runs no read-out and its agents have no ring.

### First delivery

**D22.** The first delivery reads Claude, Codex, Antigravity and Copilot.
Kimi, Cursor and OpenCode have no ring until a read-out is shown to work.

### Build note — 2026-12-11, the Codex phase (#1117)

These choices were made while the Codex read-out was planned and built.
They do not change D1 to D22.

- The vendor-neutral types are `ralphy_core::quota` (`QuotaReading`,
  `QuotaLimit`, `QuotaWindow`, `QuotaFailure`), on the side of the agent
  contract. Each adapter returns them and the CLI prints them. The daemon
  reads the printed JSON with its own types in `ralphy-daemon/src/quota/`.
  One shared reply, `quota.read`, holds the two to the same shape. There is
  no new crate: one writer and one reader are in one build.
- Each rule that picks what is shown is in one place. D18 is
  `QuotaLimit::shown_reset` in `ralphy_core::quota`, and the CLI applies it
  before it prints. D8, D15 and D16 are in the daemon, which applies them
  when it answers. The page only draws what the reply says.
- The schedule of D4 and D5: a tick every 30 s. Interest is a quota request
  in the last 2 minutes, or a live console of that agent on this daemon.
  With interest, an agent is read when its reading is 15 minutes old, and at
  once when interest returns and the reading is more than 5 minutes old. One
  read per agent runs at a time. After n failures in a row, the next read
  waits 15 minutes × 2^n, at most 4 hours.
- The CLI stops the vendor CLI after 30 s. The daemon gives the `ralphy`
  child 60 s, and then logs that it still runs.
- Every read runs in `<store>/quota-run/`, a folder that the daemon empties
  before each read. D11 asks this for Claude; the same rule holds for every
  agent.
- In this phase, a project of a peer daemon gets no reading: the route
  answers `"agents": []` for it, so the page shows `-` and never a local
  value (D1). A later phase asks the peer.

The JSON of `ralphy quota read <agent> --format json` is one line on stdout,
and the command exits 0. A non-zero exit means only a wrong command line.

```json
{"status":"ok","agent":"codex","limits":[{"group":null,"window":"weekly","minutes":10080,"used_percent":40.0,"resets_at":"2026-12-17T10:00:00Z"}]}
{"status":"none","agent":"kimi"}
{"status":"failed","agent":"codex","reason":"timed_out"}
```

`window` is `five_hour`, `weekly` or `other`. `minutes` is the length when
the reply gives one, else `null`. `resets_at` is RFC 3339 UTC or `null`.
`reason` is `not_installed`, `no_answer`, `unreadable` or `timed_out`.
Printing the vendor reply as it is was rejected: the daemon would then parse
the shapes of each vendor (D2).

The reply of `GET /api/quota?repo=<repo key>` and `GET /api/quota?local=1`:

```json
{"enabled":true,"agents":[{"agent":"codex","reading_now":false,"reading":{"taken_at":"…","ring":{"percent":40,"five_hour_full":false,"group":null},"limits":[]}}]}
```

An agent is listed when its roster row has `quota: true`. `reading` is
`null` when no reading is still good (D8), and `limits` has the shape above.
The reply crosses peers of other versions, so fields are only added. The
value in `/api/sessions` was rejected (see Considered options).

### Build note — 2026-12-11, peers, the stored reading and the setting (#1118)

These choices were made while D1, D6, D7, D9 and D21 were built. They do
not change D1 to D22.

- **The stored file.** `<store>/quota-readings.json`, written whole and
  owner-only after each new reading, and read when the daemon starts:
  `{"version":1,"agents":{"codex":{"taken_at":"<RFC 3339>","limits":[…]}}}`,
  each limit in the shape of the reply above. A file that is missing, cannot
  be read or has another version gives no reading. One file per agent was
  rejected: the order of two writers would matter for no gain.
- **The setting.** `plan_quota = false` in `<store>/daemon.toml` turns the
  reading off (D21). The daemon reads the key again on each tick and each
  reply, so a change needs no restart. While it is off, no read-out runs and
  the route answers `{"enabled":false,"agents":[]}`. A key of
  `ralphy config` was rejected: the setting is per daemon, not per project.
- **The verb.** `quota.enable`, payload `{"enabled": bool}`, writes the
  setting and replies `{"status":"ok","enabled": bool}`. A new HTTP route
  was rejected (ADR-0036 §1).
- **The peer request.** For `?repo=` of a project of a peer daemon, the
  daemon reads its peer store, and asks `GET /api/quota?local=1` of the one
  peer that holds the project, with the bearer token of that peer and the
  peer timeout of 2 s. A reply with status 200 and the shape
  `{"enabled": bool, "agents": [...]}` is passed on as it came. Any other
  answer, or no answer, gives `{"enabled":true,"agents":[]}` (D7). The daemon
  that passes the request on does not mark interest for its own agents: the
  request is interest only on the peer (D4). A project of a daemon that is
  not in the peer store gets no reading either.
- **`PEER_PROTOCOL_VERSION` does not change.** The request adds a route and
  changes no reply that a peer already sends. A peer of an older build has
  no `/api/quota`: it answers with another status or another shape, and D7
  turns that into no reading, as an older peer turns a new verb into
  "unknown verb" (ADR-0052, amendment of 2026-10-10). The reply of the route
  only gets new fields, so a peer of a newer build still has the shape the
  daemon checks.

### Build note — 2026-12-12, the files the Claude read changed (#1119)

One real read ran with the D11 flags on Windows, with Claude Code 2.1.346,
in a new empty temporary folder. The reply was marked
`local_command: "usage"` with no turn, no token and no cost, in 5.0 s. The
redacted reply is `crates/ralphy-agent-claude/tests/fixtures/usage_reply.json`.

- The files the Claude read changed, names only: `~/.claude.json`, one new
  backup of it in `~/.claude/backups/`, and most likely one file pair in
  `~/.claude/sessions/` (`<pid>.json` and a `.key` file; the snapshot cannot
  tell its process from a session of the operator). Other files that
  changed in the same seconds belong to Claude sessions of the operator that
  ran at the same time. `--no-session-persistence` kept the read out of
  `~/.claude/projects/`.
- The reply has limit lines for the current week (all models, and one per
  model family), each with a percentage and a reset time. It has no 5-hour
  line, so O1 stays open: a reply that has one must still be recorded.
- The rest of the text is statistics of the sessions on the machine; D14
  keeps none of it.

### Build note — 2026-12-12, the Claude lock and ring (#1119)

- `ralphy quota read claude` reads the version of `claude` just before the
  read-out. A read-out that is locked prints
  `{"status":"locked","agent":"claude","reason":"not_local"|"spent"|"unreadable"|"timed_out","version":"<version>"|null}`.
  Its shared reply is `quota.read--locked`. The status is not `failed`: the
  daemon must tell a failure that waits from one that must never repeat.
- The daemon writes the lock to `<store>/quota-claude-lock.json`, owner-only:
  `{"version":…,"reason":…,"at":"<RFC 3339>"}`. A new state loads it, so a
  restart keeps it.
- Each tick reads the version of `claude` for a locked agent. While it
  equals the locked one, or cannot be read, no read starts. A different
  version removes the lock and its file. A lock with a `null` version ends
  when a version is read.
- `has_quota` is `true` for Claude: its row shows the ring of the highest
  weekly limit (D15). The reply has no 5-hour line, so the five-hour mark
  stays off for Claude (D16).

### Build note — 2026-12-12, the Copilot read-out (#1120)

One real reply was recorded on Windows with Copilot CLI 1.0.124. It is the
fixture `crates/ralphy-agent-copilot/tests/fixtures/get_quota_reply.json`.
These facts do not change D1 to D22.

- The framing of `copilot --headless --stdio` is JSON-RPC 2.0 with a
  `Content-Length: <n>\r\n\r\n` header before each body, as in LSP. The CLI
  writes nothing before the first request, and writes nothing to stderr.
- Two calls, and no session and no prompt: `ping` with `{}` (the reply
  holds `"message":"pong"` and `"protocolVersion":4`), then
  `account.getQuota` with `{}`. The CLI sent no other message between them.
  It ran in an empty temporary folder, with no shell, and with
  `COPILOT_GITHUB_TOKEN`, `GH_TOKEN` and `GITHUB_TOKEN` removed, as the
  adapter's command does. The two replies came within the 30 s limit.
- The reply is `result.quotaSnapshots`, an object with one key for each
  entry: `chat`, `completions`, `premium_interactions`. Each entry has
  `entitlementRequests`, `usedRequests`, `remainingPercentage`,
  `hasQuota`, `isUnlimitedEntitlement`, `overage`,
  `usageAllowedWithExhaustedQuota`, `overageAllowedWithExhaustedQuota`,
  `tokenBasedBilling` and, when the entry has a limit, `resetDate`
  (RFC 3339 UTC, the first day of the next month).
- On the tested account, `chat` had a limit (200, 3 used, 98.6 % left) and
  `completions` had a limit (2000, none used) but no `resetDate`.
  `premium_interactions` again had `hasQuota: false`, a limit of 0 and 0 %
  left. Under D18, Copilot's ring is the `chat` entry on this account.
- The reply holds no login, account id or e-mail address, so the fixture
  has no `quota-secret-marker` to replace. A test that proves the marker
  never comes out adds it to a copy of the fixture.

## Open before this ADR is accepted

- **O1. The 5-hour line of Claude.** Record a real reply that has it, then
  complete D16.
- **O2. Copilot in WSL: closed on 2027-01-01.** The reply of 2026-11-29 with
  no entry did not occur again. Its cause is not known, because the reply was
  not kept. On 2027-01-01 Copilot CLI 1.0.73 in WSL gave the same three
  entries as 1.0.129 on Windows, for the same account. The ring was still
  missing in WSL for another reason: nvm had installed `copilot`, and the
  folder of `node` was not on the `PATH` of the daemon, so the CLI did not
  start. The read-outs of Claude, Codex and Copilot now add the folder of the
  program to the `PATH` of the child.

## Consequences

- The daemon starts vendor CLIs in the background. In the tests, the
  read-outs of Codex, Antigravity and Copilot wrote logs, caches or config
  files of those CLIs.
- Three of the four read-outs are marked experimental by the vendor or have
  no documented reply shape. A new CLI version can remove a ring with no
  error on the screen. The log is where this is found.
- After a change of account, the old account's numbers stay until the next
  reading, at most 45 minutes. Ralphy does not know which account a reading
  came from.
- A use outside this environment (a web page, a phone, another machine)
  appears at the next reading.
- The ring, the `›` button and the details need their entry in
  `docs/DESIGN-SYSTEM.md` before code. Size (22 to 26 px) and colors are
  chosen on a prototype in the ADE theme, with `7`, `40` and `100`, at
  desktop and phone width.
- The subcommand of D2 and the route of D6 go into the adapter inventory of
  ADR-0040 and the fact index of `docs/ARCHITECTURE.md`.

## Considered options

- **A `statusLine` in each Claude console.** Its fields are documented. A
  `statusLine` given by `--settings` replaces the operator's one as a whole
  (inferred from the settings precedence), so Ralphy would have to run theirs
  itself. A configured status line also hides some footer hints. It gives a
  number only after a reply in an open session.
- **Call the vendor's usage API with the token on disk.** It works with no
  CLI command, but it depends on an undocumented API and on where each CLI
  keeps its token. D3 keeps it only as a last resort.
- **Counting tokens.** There is no limit to compare them with.
- **Always `premium_interactions` for Copilot.** On the tested account it has
  no quota, and the documentation does not tie it to the CLI.
- **The peer pushes the value on a channel.** The value is shown sooner. It
  needs a new channel kind, relay, reconnection and tests; a peer's general
  pushes are dropped today (`peer/client/channel.rs`). With a read every 15
  minutes, this was judged not worth the code. That was not measured.
- **Add the value to `/api/sessions`.** A quota exists with no console, that
  reply is a list of consoles, and that route asks every peer.
- **Read on the attention tick.** The tick does not mean that someone looks
  at the project.
- **The 5-hour window on the ring, or two rings.** The operator chose the
  weekly one. The 5-hour block is the mark of D16.

## Compliance

- D1: checked by `a_peer_project_shows_the_peer_reading`
  (`crates/ralphy-daemon/tests/quota_peer.rs`) with two daemons on one
  machine. Two real accounts are not checked by code.
- D7: checked by `a_silent_peer_gives_no_reading` and
  `a_peer_without_the_quota_route_gives_no_reading` (same file).
- D2: checked by `daemon_manifest_has_no_vendor_dependency`
  (`crates/ralphy-daemon/src/roster.rs`) for the dependency. That the daemon
  starts no vendor CLI for a quota is reviewed in the PR.
- D3: not checked by code: this version reads no credential; a change that
  adds one is reviewed against ADR-0072.
- D6: not checked by code yet: the build adds a test that the route answers
  while a read-out is blocked.
- D9: not checked by code yet: the build adds a test that pins the fields of
  the stored file.
- D11, D12: not checked by code yet: the build adds tests with a helper
  binary for the argument list, the empty folder, and the lock after a reply
  that reports a turn.
- D13: not checked by code: reviewed in the PR.
- D14: not checked by code yet: the build adds a test that a reply with
  other text leaves none of it in the stored file or the log.

## Amendment (2026-12-22): only a possible cost locks the Claude read-out

- Measured on 2026-12-22: the Claude ring showed no number for days. One
  read-out failed on Claude 2.1.353, the lock held until `claude` updated
  itself to 2.1.355, and the next read worked. Both versions read
  `/usage` with no cost. A failure that happens once must not stop the
  reading until the next release of the CLI.
- D12 now locks only for `not_local` and `spent`: the two replies that show
  a call that may cost. A time-out and a reply that cannot be read are the
  failures `timed_out` and `unreadable` of every agent, and wait as D5
  says: 15 minutes, doubled for each failure in a row, at most 4 hours. The
  flags of D11 keep one such read under one cent.
- A lock already on disk with the reason `unreadable` or `timed_out` no
  longer holds: the daemon removes it at the next tick. The locked line of
  the CLI keeps the four reason words, so an older CLI still parses.

## Amendment (2027-01-02): Grok Build, and a refused call wins over the percent

- D22 now includes Grok Build. Its read-out is `grok usage --json`, run with
  the operator's own setup, the account of their consoles. It calls no model.
  Measured on Grok Build 2.0.31.
- The reply has one percentage. `period` is `weekly` on the Premium plan, so
  the ring shows it by D15. On the Free plan `period` is `null`: the limit has
  the window `other`, no length, and the group `Plan`.
- Signed out, the command ends with exit code 1. This is the failure
  `no_answer`, and D8 and D5 apply.
- Two Free accounts were refused at 51.5 % and 53 % of the plan, and the
  read-out still said `status: ok`. This may be a defect of the vendor, so
  Ralphy has no rule about a number near 50 %. Instead, **a refused call wins
  over the percentage**: the ring is red with the clock of D16, the number
  stays the one the vendor gives, and the details say `Usage limit reached`.
- A refusal is seen in two places: a Grok Build console whose last turn
  stopped at a usage limit, and a run that waits for the end of a limit and
  uses only Grok Build. The refusal of a console ends when a later turn of a
  Grok Build console works, or when a new reading has another reset time (a
  new period, or another account). The refusal of a run ends with its wait.
- The refusal of a console is stored with the reading (`refused_at`), so a
  restart of the daemon keeps it. The reply of `GET /api/quota` has the new
  field `refused` in `reading`; a peer of an older version sends none, and it
  counts as false.
- Only Grok Build has this rule. For the other agents a percentage below 100
  was never seen together with a refusal.
- Checked by the tests of `crates/ralphy-daemon/src/quota/refusal/tests.rs`
  and `a_refusal_survives_a_restart`.
