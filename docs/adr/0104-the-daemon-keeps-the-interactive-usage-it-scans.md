# The daemon keeps the interactive usage it scans

Status: accepted
Kind: structural
Protects: observability and cost, recoverability

Amends ADR-0033 (§2: the rejection of a stateful harvester; §3: what the
`usage` verb returns; §4: durability is the platform's).

## Context

The ledger keeps the tokens of every **run** for as long as the operator
keeps `~/.ralphy/usage/` (ADR-0008). **Interactive usage** has no such
record. The **usage scan** reads it from the **session stores** each time,
and keeps nothing on disk (ADR-0033 §2, narrowed by its amendment of
2026-12-10 to a memo in memory only).

ADR-0033 §4 gave durability to the external events platform: it polls the
`usage` verb and upserts by `session_id`. It accepted the loss of the
interactive history when the platform is down for longer than a vendor
keeps its sessions. Claude Code prunes them after about 30 days
(`cleanupPeriodDays`); the other vendors give no retention promise.

In practice the platform does not run for most operators. The cost of the
work an operator does by hand with an agent is then visible only for as
long as the vendor keeps the session, and then it is gone. The run side has
close control of its cost; the interactive side does not.

The scan is cheap to repeat: the memo of 2026-12-10 parses only the files
whose size or modified time changed.

## Decision

**D1.** The daemon keeps the interactive usage it scans in an **interactive
usage file**, one JSONL file per repo, under
`~/.ralphy/usage/interactive/`. A session that the scan attributes to no
registered repo goes to `~/.ralphy/usage/interactive/_unattributed.jsonl`.
The files are in a subfolder because the ledger reader reads every `.jsonl`
file in `~/.ralphy/usage/` as ledger lines
(`crates/ralphy-daemon/src/usage.rs`, `run_records`).

**D2.** The file is append-only. One line is a **usage snapshot**: the
totals of one vendor session at one moment. It holds `session_id`, the
agent, the model, the **tokens** (or `null` when the vendor gives no count),
`lower_bound` when the scan marks it, the repo, and the first and last
timestamps of the session. A line never holds a cost in USD and never holds
a difference from an earlier line.

**D3.** The daemon appends a snapshot of a session only when it differs from
the last snapshot of that session in the file: other totals, or, for a
session with `tokens: null`, a later last timestamp. Writing the same scan
twice appends nothing.

**D4.** The daemon writes after each usage scan it already runs (the Usage
view, the `usage` verb), and from a timer once an hour. The timer runs the
same scan; it does not need an open ADE.

**D5.** A reader keeps the last snapshot of each `session_id` in the file.
It never sums the snapshots of one session.

**D6.** Each daemon keeps the sessions of its own machine only. A daemon
never writes a snapshot it received from a peer. The Usage view joins the
peers as it does today.

**D7.** The interactive usage of a daemon is the join of its files and of
the live scan. For one `session_id`, the record with the latest last
timestamp wins; on a tie, the live scan wins. A session whose `session_id`
is in the ledger belongs to a run and is left out, in the files as in the
live scan (ADR-0033 §5).

**D8.** The cost is priced when it is read, from the tokens and the model,
as for the ledger. A change of a price changes the whole history the same
way.

**D9.** The `usage` verb returns the join of D7, filtered by `since` on the
last timestamp. Its reply keeps its shape. The external platform stays a
destination that may copy the usage; it is no longer the only place that
keeps it.

**D10.** A snapshot does not expire. The daemon deletes no line of an
interactive usage file.

**D11.** The local `ralphy usage` command still reads the ledger only. This
ADR does not decide an `--interactive` option.

## Consequences

- ADR-0033 §2 rejected "a stateful harvester appending interactive lines to
  the ledger". This ADR keeps the reason for that rejection: there is no
  watermark, no delta and no state file. A snapshot is a total, and the
  last one wins, so a repeated or a lost write cannot count a token twice.
  The scan itself stays a read with no state; the files are a separate
  output of it.
- ADR-0033 §4 changes. The daemon keeps the interactive history, and the
  platform also gets the sessions that a vendor pruned while the platform
  was down.
- The first scan after this ships keeps every session the vendors still
  have, about 30 days for Claude. Sessions pruned before that are not
  recovered.
- A session stays in the files after its vendor prunes it. The Usage view
  shows the same totals before and after the prune.
- A peer that is off shows no interactive usage until it is back. Its
  history is not lost: it is on its own disk.
- The files grow by about one line for each hour in which a session
  changed. A compaction that keeps the last line of each session would lose
  nothing; it is not part of this decision.
- The files hold vendor session ids, as the ledger already does for runs.
  A vendor session id can resume a session (ADR-0033 amendment of
  2026-12-10), so the files get the same protection as the ledger on disk,
  and no browser reply carries the ids.
- `CONTEXT.md` gains **Interactive usage file** and **Usage snapshot**, and
  the line of **Interactive usage** that says "never in the ledger" stays
  true. The fact index of `docs/ARCHITECTURE.md` §7 names the new files
  when the code ships.

## Considered options

- **Write only when the Usage view opens.** Rejected: a session driven in a
  terminal outside the ADE, in a month when nobody opens the Usage view, is
  pruned by the vendor before it is kept. That is the cost this ADR exists
  to keep.
- **Write when an ADE console closes.** Rejected: it misses the sessions of
  an outside terminal and the **supervised sessions**.
- **One file per session.** Rejected: thousands of small files, each one
  rewritten.
- **One file rewritten with one line per session.** Rejected: a rewrite
  that stops halfway can lose every session; an append loses at most its
  last line.
- **Keep the peers' sessions in the local daemon too.** Rejected: one
  session would be in two places, and the join would need one more rule to
  count it once.
- **Keep only the sessions that have tokens.** Rejected: Cursor sessions
  and the `lower_bound` mark would change after a prune, and a lower bound
  would then look exact.
- **The live scan always wins.** Rejected: when a vendor trims part of a
  live session, its live total drops and the kept history would lose
  tokens.
- **The larger total wins.** Rejected: the scan may correct a count down
  (the Claude dedup by `message.id`), and the larger total would keep the
  old error.
- **An expiry after N months.** Rejected: the ledger does not expire, and
  an expiry is one more setting with no use case today.

## Compliance

- D1: not checked by code: reviewed in the PR (a test of the writer pins
  the folder).
- D2: not checked by code: the writer's tests pin the fields; no xtask
  check reads the file format.
- D3: not checked by code: a behavior test of the writer.
- D4: not checked by code: the timer needs a running daemon.
- D5: not checked by code: a behavior test of the reader.
- D6: not checked by code: reviewed in the PR.
- D7: not checked by code: a behavior test of the join.
- D8: not checked by code: reviewed in the PR (no USD field in D2).
- D9: not checked by code: the reply shape is pinned by the existing
  `usage` verb tests.
- D10: not checked by code: reviewed in the PR.
- D11: not checked by code: reviewed in the PR.

## Amendment 2026-12-14 — a snapshot is kept per session and model

D3, D5 and D7 say "session". The key is the agent, the model and the
`session_id` together. The usage scan gives one record for each session and
model, so a session that used two models has two records, and a key of
`session_id` alone would drop one of them. D3 compares a snapshot with the
last snapshot of the same key; D5 keeps the last snapshot of each key; D7
joins by that key. The ledger rule of D7 still leaves out every record whose
`session_id` is in the ledger, whatever its model.

The review of the first build added two more rules:

- **D7.** The ledger rule reads the whole ledger, not only the lines after
  `since`. A run's session may be in the live scan before its ledger line
  is written, so the daemon can keep a snapshot of it. A ledger line older
  than `since` still marks that session as a run's. A run that ends with no
  ledger line stays interactive usage: no other place records its cost.
- **D1.** A usage folder belongs to one daemon. The Windows daemon and its
  WSL peer each read their own home, so they never append to the same file.
  A setup that points both at one folder is not supported: there is no lock
  between two processes.
