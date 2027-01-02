# The adapter onboarding contract: what Ralphy asks of a new agent CLI vendor

Amended by ADR-0077 (proposed: each adapter may implement `review`, and the review charter joins the prompts).

Ralphy has onboarded four vendors (Claude, Codex, OpenCode, Kimi) and each time
the same knowledge was rediscovered by reading the previous adapter. The
per-vendor ADRs (0004, 0005, 0028) record *decisions*; none of them records the
**questions**. This ADR does: it is the vendor-neutral checklist a fifth,
sixth, or seventh vendor is probed against, and the wiring inventory an adapter
must satisfy before it can be called complete.

It is deliberately a **contract, not a framework**. ADR-0002 already settled
that there is no shared "headless runner" the vendors bend to fit — the only
thing that must match is the `Outcome` the core receives, not how it was
produced. This ADR does not walk that back. It standardizes the *interrogation*
and the *inventory*, and leaves every answer free.

Status: **accepted**. Amends nothing. First application:
[docs/research/copilot-cli-adapter-spike.md](../research/copilot-cli-adapter-spike.md).
**Amendment 1** (2026-07-20, from the Cursor spike) adds §C11 and four
sharpenings — see the end of this file.
**Amendment 2** (2026-07-20, from the Gemini spike) corrects the wiring
inventory against measured drift: Tier 1's size and file list, and two Tier 3
sites this ADR never named (`config.rs`, `run.rs`). Measured by enumerating every
file referencing **Copilot** — the most recently *implemented* vendor
([ADR-0041](./0041-copilot-adapter.md)) — outside its own crate: **24 files**.
Evidence in [the Gemini spike, §C](../research/gemini-cli-adapter-spike.md).
**Amendment 3** (2026-10-01) lets the ADE console prepare an owned
configuration root through a CLI subcommand, instead of refusing until a run has
made one — see the end of this file.
**Amendment 5** (2026-11-12) records the Antigravity adapter: the first vendor
exception to C12 rule 4, and the drift found in the wiring inventory — see the end
of this file.
**Amendment 6** (2026-11-12) records the removal of the Gemini adapter: the
owned-root paragraph and the layout pin now describe Antigravity — see the end of
this file.
**Amendment 4** (2026-10-28) adds §C12, the rules for a hook command, sharpens
C3, and adds the state source to Tier 4 — see the end of this file.
**Amendment 7** (2026-12-03) adds the adapter's mark to the roster, one more
Tier 4 item — see the end of this file.

Amended by ADR-0114 (proposed: C12 rule 5, for a vendor with no hook event
before the prompt: a prompt that the hook blocks is the proof; and a shared file
name is identified by its version).

## How to use this ADR

Three phases, in order. **Phase 2 may not begin until Phase 1's capability
matrix is filled in with observed evidence** — not documentation, not
inference. Every row cites a command that was actually run and its output.

1. **Probe** — answer the C-questions (§Capability matrix) against the real,
   installed CLI. Record raw evidence in `docs/research/<vendor>-cli-adapter-spike.md`.
2. **Decide** — write `docs/adr/00NN-<vendor>-adapter.md` as D1..Dn, one
   decision per unresolved axis, each citing the spike.
3. **Wire** — work the §Wiring inventory. It is exhaustive as of this ADR;
   an item that no longer exists is an amendment to *this* file, not a silent skip.

## Capability matrix — the questions every vendor must answer

### C1 — Invocation and the headless contract

- What is the **headless one-shot** invocation (the `-p` analog)? Is there one?
- Does the prompt go on **argv or stdin**? *(Argv has a hard OS ceiling —
  ~32 KB on Windows. Ralphy's `prompt.execute.md` is ~24 KB **before** the issue
  body is appended, so argv is a latent truncation bug. Prefer stdin whenever
  the vendor accepts it; if argv is the only channel, this is a blocking finding.)*
- Which flag grants **full autonomy** (auto-approve every tool)? Non-interactive
  mode usually *requires* it.
- Is a **PTY** required for subscription billing (the Claude particularity,
  ADR-0002), or is headless billed the same?
- What is the **working-directory** flag, and does the CLI honour the spawned
  process's cwd?

### C2 — The output stream

- What **structured output** modes exist, and is one mandatory for correctness?
  *(Kimi's rich TUI renderer crashes on a cp1252-redirected stdout — ADR-0028 D5.
  Assume the default renderer is hostile to capture until proven otherwise.)*
- Is the stream **line-delimited JSON**? Enumerate the `type` discriminators.
- Is there an explicit **terminal envelope** (a final "the run is over" record),
  or does the stream just stop? An envelope is worth a lot: it distinguishes a
  clean finish from a truncated capture.
- How is the **final assistant message** identified? *(The recurring shape:
  the last assistant record with text and **no** tool requests.)*
- Does any stream field claim to report **progress** (files changed, lines
  added)? **Verify it against a HEAD diff before trusting it** — a vendor that
  reports only its own write-tool activity will report zero for work done
  through a shell tool.

### C3 — Completion and the sentinel

- Does the vendor reliably emit an operator-chosen token as the **last line** of
  its final message? Test it explicitly — this is `DONE_SENTINEL`'s whole basis.
- Are there **semantic exit codes** beyond 0/1? *(Kimi's `75 = RETRYABLE` is the
  cleanest limit signal any vendor has offered — ADR-0028 D9.)*
- Is there a **hook mechanism** (a Claude-style Stop hook) that would give
  deterministic completion instead of text scraping?
- Which signals fill `CompletionSignals` (ADR-0023 Camada 1)? Ordering is **not**
  a vendor decision — it always delegates to `classify`.

### C4 — Models

- Is the vendor **single-model** or **multi-model**?
- Is there a **free, deterministic** way to enumerate available models?
  *(Beware: asking the agent in-band — `-p "/model --list"` — is a paid model
  round-trip whose output is generated prose, not a listing. It is
  non-deterministic across runs. Never build on it.)*
- Does the **documented** model list match the **entitled** list for the
  operator's plan? These diverge; the documented list is not a contract.
- Does the vendor **auto-route** when no model is pinned, and does the stream
  disclose the chosen model? If routing is per-turn, a single run can span
  several models — `Usage::fold_usage` (heaviest-model attribution) is then
  load-bearing, not cosmetic.
- Is there a **reasoning-effort** knob, and is it orthogonal to model choice?
- Does the vendor **reject an unknown model** deterministically, before any paid
  call? Quote the exact error — it becomes an actionable stop.
- Is model availability scoped to the operator's **plan or subscription tier**?
  If so, *the same adapter code must work at every tier* — which means model
  resolution is `Option<String>`, omitted from argv when `None`, never a
  hardcoded default. **Probe at more than one tier before believing a model
  list**, and never let a vendor's own documentation stand in for entitlement.
- **Every reachable model id must land in `PriceTable::default`** (ADR-0034) or
  every run logs "unknown model".

> **Probe technique — the deliberate-failure debug log.** A rejection is free; an
> acceptance costs a real call, so a probe loop over candidate ids is not
> viable. Instead, force a failure *late*: invoke with a deliberately invalid
> model and full debug logging to a scratch directory. Vendors fetch their model
> catalog before validating the flag, so the catalog — often with entitlement
> tiers and the rate card — lands in the log at zero cost. The same run's
> "falling back to default model X" line reveals the operator's tier. This
> generalizes to any vendor whose CLI logs its own control-plane responses, and
> it is the cheapest enumeration Ralphy has found.

### C5 — Authentication

- Which command does the operator run to log in? It must appear verbatim in the
  adapter's `<VENDOR>_AUTH_ERROR_MSG`.
- **Probe the logged-out state deliberately** and record the exact exit code and
  stderr marker. This is the only cheap way to get the ADR-0013 detector right,
  and it is unrecoverable once you log in — do it first.
- Where does the credential live (OS credential store, plaintext file, env)?
- Which **environment variables** does the vendor read for auth? Any that Ralphy
  or its sibling tooling also sets is a **cross-contamination hazard** and must
  be scrubbed or deliberately allowed (the `ANTHROPIC_API_KEY` precedent).
- Detection stays **behavioral** (exit code + stderr marker), never
  credential-file inspection — that is the settled house style.

### C6 — Usage and the session store

- Where is the session store, and what is its **topology**: flat JSONL, nested
  JSONL, or a database?
- Can Ralphy **mint the session id** before spawning (a `--session-id` analog)?
  If yes, prefer it: lookup becomes a direct key and the ADR-0008 D10
  snapshot-diff ("appeared-over-grew") is unnecessary. If no, snapshot-diff.
- Are per-call token records **cumulative** (keep-last, Codex) or **incremental**
  (sum, Kimi)? Getting this backwards silently multiplies or divides the bill —
  write the test so the wrong choice fails.
- Do records carry **model attribution** per call?
- Are cache-read and cache-creation tokens **separable**? They must never be
  folded into `input` (ADR-0008 D2).
- Is billing denominated in **tokens** or in a vendor credit unit? A credit unit
  is not a token count; if both are available, record both and be explicit about
  which one drives `Usage`.
- What does `ralphy-usage-scan` need (ADR-0033)? A pure, read-only,
  never-erroring `scan_<vendor>` that tolerates a missing store.

### C7 — Limits

- How does a quota exhaustion **surface**: exit code, structured stream record,
  or prose?
- Is there a **schedulable reset hint**? If the hint is unreliable, discard it
  and emit `Limit(None)` — ADR-0030's synthetic ~30-minute cadence then applies
  automatically. **Do not force `--stop-on-limit`**; that mechanism was removed.
- For a multi-provider vendor, match on a **limit class** (a regex over
  "rate limit | quota exceeded | too many requests | …"), never one provider's
  phrasing — OpenCode's `usage_limit_regex` is the reference.
- Is there an operator-facing **spend cap** flag, and is it a hard or soft cap?

### C8 — Skills and prompts

- How does the vendor discover **skills**: an explicit flag, a config
  environment variable, or a conventional directory? *(If it already reads a
  directory Ralphy's ecosystem populates, materialization may be free — but
  verify from the stream that the skill actually loaded.)*
- Does the vendor have a **native plan mode**, and does it fit Ralphy's
  "write `.ralphy/plan.md` yourself" contract? *(It usually does not: native
  plan modes persist to vendor-private stores and signal completion out-of-band.
  Rejecting it is the norm — say so explicitly rather than silently.)*
- Which of the **8 overlay slots** does this vendor fill (`execution-model`,
  `self-review-step`, `self-review-guidance`, `ledger-example`,
  `planning-mode-intro`, `skill-invocation`, `stages-section`, `mode-rules`)?
  An empty slot is a valid deliberate absence.
- **Every vendor gets its own `overlay.<vendor>.md`**, even if all 8 slots are
  empty — the assembly test is the anti-drift gate.

### C9 — Blast radius and the product ethos

Ralphy **never pushes and never opens PRs**. A vendor that ships capabilities
which would do so on the agent's behalf is a direct conflict, not a preference.

- Does the vendor bundle **MCP servers by default**? Which, with what scope, and
  under whose credential?
- Can the session be **exported or remotely controlled** by a third party? What
  is the default, and which flag disables it?
- Does the vendor offer **delegate-to-cloud / open-a-PR** verbs the agent could
  reach unprompted?
- Does the vendor spawn **background tasks** that can outlive the run?
- Does it read **repo-local instruction files** that would compete with Ralphy's
  charter, and can that be disabled?
- Does it **auto-update** itself mid-run?

Every "yes" needs an explicit stance in the vendor ADR: forced off, forced on,
or deliberately left to the operator.

### C10 — Cross-platform and I/O hygiene

- Console-encoding traps on Windows (cp1252 crashes; UTF-8 env vars that flip
  the CLI into TUI detection — ADR-0028 D5).
- Which env vars must be **removed** vs **set** on the child.
- Binary resolution: always `resolve_program`, never `Command::new("vendor")`.
  Probe non-PATH install locations (`~/.local/bin`, winget shims).
- `ACCEPTS_IMAGES` (ADR-0025): does the **headless** path expose an attachment
  channel? A model that advertises vision but has no headless delivery path is
  `false`.

## Wiring inventory

An adapter is not done when its crate compiles. These are the edit sites,
verified at the time of writing. Ordered by how easy they are to forget.

**Tier 1 — the crate** (`crates/ralphy-agent-<vendor>`, **~3 600 LOC over ~11
files** measured against `ralphy-agent-copilot`, deps: `anyhow, tracing,
serde_json, include_dir, ralphy-core, ralphy-adapter-support`):

| File | Owns |
| --- | --- |
| `lib.rs` | `impl Agent`, `ACCEPTS_IMAGES`, the plan-prompt `include_str!`, the three budget builders (`with_max_minutes_per_issue`, `with_idle_minutes`, `with_run_deadline` — `build_agent` calls all three) |
| `command.rs` | Two command builders (run + one-shot); argv, stdio piping, env hygiene |
| `auth.rs` | `<VENDOR>_AUTH_ERROR_MSG` + `is_<vendor>_auth_error` (+ limit predicate if text-based) |
| `outcome.rs` | Stream→text parse, `CompletionSignals` fill, the degraded predicate, the single `HeadlessCall` site |
| `usage.rs` | Store locator (`home_scoped_path`), record parser, fold via `Usage::fold_usage`, `session_id` extractor |
| `tasks.rs` | The four one-shots: `diagnose_repo`, `draft_issues`, `triage_issues`, `consolidate_knowledge` |
| `skills.rs` | `include_dir!` + `materialize_assets`, if the vendor supports skills |
| `settings.rs` | The vendor's persisted settings struct + `SECTION`, if it has any operator-tunable axis. **Pairs with `config.rs` in Tier 3** — one is useless without the other |
| `catalog.rs` · `effort.rs` · `guards.rs` | Vendor-shaped extras: a model catalog read at runtime, a reasoning-effort vocabulary, in-band assertions that a kill switch actually took. Present in Copilot; each is optional, but **budget for two or three of them** |

**Tier 2 — the prompt**: `assets/prompts/plan/overlay.<vendor>.md`, regenerate
(`RALPHY_REGEN_PROMPTS=1 cargo test -p ralphy-core --test prompt_assembly`),
register in that test's `VARIANTS`.

**Tier 3 — the registry** (hand-maintained; the CLI has one agent enum, and
the daemon has its own, in Tier 4):

`cli/agent.rs` `CliAgent` + `ALL` (**the array length is hardcoded — bump
it**) + `cli_name` + `accepts_images` · `init/gate.rs` `agent_logged_in`'s
argv arm · `run/wiring/agents.rs` `build_agent` · **`run.rs`**
(loads the vendor's settings section and threads the resolved values through —
distinct from `wiring.rs`) · **`config.rs`** (see below) · four one-shot
dispatch matches (`init/run.rs`, `init/issues.rs`, `triage.rs`, and
`main.rs::consolidate_with_agent`) · `main.rs::consolidate_defaults` ·
`models.rs` `plan_action` (only if the vendor can list models) ·
`pricing.rs` `PriceTable::default` · `runstate/capture.rs` `EMIT_CALL_SHAPES`
and `MIGRATED_EMITTERS` (ADR-0039) · workspace + CLI `Cargo.toml`.

**`crates/ralphy-cli/src/config.rs` is the most-forgotten file in this tier**,
because it is not a single match arm but **~10 distinct edit points in one
file**: the `<Vendor>Settings` import, the `KEYS` array, the `KEYS` help blurb, a
`with_<vendor>` load-mutate-store helper, and arms in `set`, `unset`, the human
`print`, and the JSON emitter — plus its own round-trip tests. Any vendor with a
tunable axis (a per-phase model, a reasoning effort, an escape hatch) lands here,
and a vendor wired everywhere *except* here compiles cleanly and silently
ignores the operator's `ralphy config set`.

**Tier 4 — usage scan and daemon**: `usage-scan/src/<vendor>.rs` +
`<Vendor>Scan` + the `pub mod`/`pub use` · the path resolver and
`daemon/src/usage/vendors.rs::interactive_records` · the daemon's store-path plumbing — a new
`daemon::StorePaths` **field** and its one construction site in `serve()` (the
`router`/`usage_route` signatures take the whole struct, so they are no longer
per-vendor edits) ·
**`daemon/src/session/spec.rs::Agent`** (re-exported as `session::Agent`) — the third agent enum, plus its two matches
(`from_query`, `program_name`), `daemon/src/dispatch.rs::agent_flag`, and
`daemon/src/roster.rs::accelerator` — an exhaustive match, so a new variant does not compile until it is given a keyboard digit (`8` is free; `9` opens the console menu's command field and `0` is the plain console's).
Since #304 the ADE's LIVE menu is no longer an edit site: it renders from
`GET /api/agents`, the roster the daemon serves from its own `Agent::ALL`. One
frontend site remains, and only one:
`daemon/assets/ui-demo/wb-seed-agents.js::WB_SEED_ROSTER` — the seed the
`file://` walkthrough falls back to when no daemon answers.
It is deliberately unpinned (a test would re-impose the frontend edit this
removed), so a vendor missing from it costs nothing but its absence from the
static demo.

*Amended:* this seed used to live at `assets/ui/wb-agents.js::DEMO_ROSTER`.
`assets/ui/` is the directory the daemon embeds whole via `include_dir!`, so the
roster shipped in every binary and was served — unauthenticated — to anyone who
could reach the port. It now sits in `assets/ui-demo/`, a sibling the embed does
not reach, loaded only by the demo. The edit site is still exactly one, and it is
still the only frontend site.

A vendor whose CLI is **not on `PATH`** (Cursor: two names, three install roots,
on `PATH` under neither) needs one more thing here: a **core-free locator the
daemon can call**. `program_name` resolves a bare name against `PATH`, so such a
variant compiles, passes review, and then fails to launch. ADR-0032 §10 bars the
daemon from importing the core, hence from importing the adapter crate — put the
locator (and any spawn-time policy gate the interactive launch must also honour)
in `ralphy-proc-util` and have the adapter delegate to it (ADR-0042 D19).

A vendor whose containment is an **owned configuration root** (Gemini:
`GEMINI_CLI_HOME` + a `--policy` document, ADR-0043 D4/D6) needs two more things,
because the interactive launch bypasses the adapter entirely. First,
`SessionSpec` carries `args` AND `env`, applied on the `Session::spawn` path only
— a launch spec that sets one and not the other yields a child the operator
believes is contained and is not. Second, the daemon cannot GENERATE that root
(ADR-0032 §10 bars importing the adapter, and duplicating the generator would
drift from the operator's imported rules). When the root is absent, the session
route asks the CLI to prepare it — `ralphy gemini prepare-root`, the adapter's
own generator — and checks for the policy document again. It still **fails
closed**: if the document is still missing, the launch is refused with the CLI's
reason, BEFORE `spec_for` and before any spawn (Amendment 3). The layout
constants it duplicates are
pinned against the adapter's own source
(`session.rs::the_gemini_root_layout_matches_the_adapters_own`), the same way the
Claude console-name key is.

Treat `session::Agent` as the canary, not `agent_flag`. This tier has *already
been missed once*: Kimi shipped a full adapter and a `daemon/src/usage.rs` path
resolver while remaining absent from the daemon enum, so the daemon could
account for its tokens but not launch it (issue #228, fixed). Nothing complained,
because `agent_flag` is exhaustive over the daemon's own enum — a missing variant
there compiles cleanly and always will. The failure surfaces at runtime, three
layers deep: `Agent::from_query` returns `None` → `ArgvError::BadParam("agent")`
→ the daemon spawns nothing. Add the variant first and let the compiler walk you
through the rest.

**Tier 5 — the tests that will trip you**: `prompt_assembly` ·
`capture.rs::no_vocabulary_literal_outside_emit` · the `pricing.rs` model-id
assertion · `gate.rs`'s `accepts_images` assertion · `cli.rs`'s `--agent` round
trip · `daemon/src/lib.rs`'s `/api/usage` coverage. Adapter tests are inline
`#[cfg(test)] mod tests`, not a `tests/` directory. A subprocess helper bin is
normally **not** needed — `adapter-support`'s `headless_test_child` already
covers the process plumbing.

## Consequences

- The **capability matrix is the deliverable of a spike**, and a spike with an
  unanswered C-question is not finished. "The docs say X" is not an answer to a
  C-question; a command and its output is.
- **The logged-out probe is destructive of its own evidence.** C5 must be run
  before the operator authenticates, or that signature costs a logout to recover.
- **Three agent enums and five tiers** is the real cost of a vendor, and most of
  it is outside the adapter crate. Measured against Copilot: **~11 files inside
  the crate and 24 outside it**. Anyone estimating "just write the adapter" is
  estimating Tier 1 only — well under half the work.
- This ADR is expected to **drift**, because the wiring inventory tracks live
  code. Drift is repaired by amending this file, which is cheaper than the
  current alternative of re-reading four adapters.
- Nothing here constrains an adapter's *answers*. A vendor free to be nothing
  like the other four remains a first-class citizen (ADR-0002); this contract
  only insists the differences were **found on purpose** rather than discovered
  in production.

---

## Amendment 1 — 2026-07-20, from the Cursor spike

Source: [docs/research/cursor-cli-adapter-spike.md](../research/cursor-cli-adapter-spike.md).
Cursor answered every C-question, and in doing so exposed one axis this contract
did not ask about at all, plus four places where an existing question let a
wrong answer through. Nothing below invalidates a prior spike; Copilot and Kimi
simply happen to answer C11 with "no".

### C11 — Persistent state the vendor owns and Ralphy can corrupt

The contract assumed a run is a pure function of argv, env and cwd. It is not.
Cursor keeps an operator config (`~/.cursor/cli-config.json`) that is **both an
input and an output** of a run: `--model` writes four keys into it, and a run
that *failed* keeps the write. Every subsequent invocation that passed no
`--model` then inherited a model the account could not use and failed too —
including invocations from a different tool sharing the same config.

- Does the vendor keep a **config file the CLI itself writes**? Where, and which
  flags mutate it?
- **Does a failed run roll the mutation back?** Probe this deliberately: run a
  flag that is rejected, then run again without it.
- Which settings in that file **override or veto argv**? (Cursor's `--force` is
  *"unless explicitly denied"* by a `permissions.deny` list the operator owns.)
- Is there a **config-dir env var** (`CURSOR_CONFIG_DIR`, `XDG_CONFIG_HOME`)
  that would let Ralphy run against isolated state instead of the operator's?
- **Does the vendor push content onto the operator's disk mid-run?** Cursor
  downloaded 17 vendor-authored skills — including PR-opening guidance and two
  that mutate the operator's own configuration — on first authenticated run.

The rule that follows: **an adapter must state every argv flag explicitly,
including the ones whose value is "the default"**, because on a vendor with
write-back, omitting a flag does not mean "default" — it means "whatever the
last invocation left behind".

### Sharpenings to existing questions

**C9 — add: does a run transmit the repository off the machine?**
Not "does the vendor have a cloud feature", but: does an ordinary headless run
send source code to the vendor's servers, and can that be turned off? Cursor's
first run uploaded a merkle tree of the **parent** repository — 476 sync lines —
from a task forbidden to read files, with the vendor's own privacy flags on.
Scoping cwd does not scope the upload. **Verify the opt-out by controlled A/B on
two fresh repositories**, because a second run against an already-known repo is
silent whether or not the opt-out works. And check the opt-out's collateral: one
of Cursor's two ignore files also disables the agent's edit tool, which the
agent then routed around via its shell.

**C8 — add: whose skills does it read?**
Ask which directories the vendor scans, then **plant a marker `SKILL.md` in each
candidate root and have the agent list what it sees** — documentation is not
evidence here. Cursor deliberately reads `~/.claude/skills`, `.claude/skills`,
`~/.codex/skills` and `.codex/skills` for "backward compatibility", and injected
78 skills — the operator's entire unrelated library — into a single request.
This cuts both ways and both are findings: free materialization for Ralphy, and
cross-vendor leakage with no CLI-side allowlist.

**C3 — add: a documented hook is not a working hook.**
Cursor documents a `stop` event ("called when the agent loop ends") that would
have given deterministic completion. Registered alongside two other events in a
project `hooks.json` and exercised by a real run, **only
`beforeShellExecution` fired**. If a hook mechanism is the reason an adapter
plans to skip `DONE_SENTINEL`, that hook must be observed firing **in the
headless path**, not read about.

**C10 — add: one vendor, several binary names, none on `PATH`.**
Cursor installs as `agent` *and* `cursor-agent` (`.cmd` + `.ps1` on Windows,
plus a `versions/` tree), off `PATH` on both platforms, and its own CI docs
name a third install location. `resolve_program` resolves through `PATH`; a
vendor that never lands there needs an explicit probe list, and the adapter must
try **every** name the vendor ships.

### One consequence for the wiring inventory

C6 may legitimately answer **"there is no local usage store"**. Cursor reports
tokens only in the live stream envelope and persists none of it, so
`ralphy-usage-scan` (ADR-0033) cannot see interactive sessions for such a
vendor. Tier 4's `usage-scan/src/<vendor>.rs` is still written — it enumerates
sessions and reports tokens as unavailable. **Stating the gap is the deliverable;
inventing a number is the failure.**

## Amendment 3 — 2026-10-01, the console prepares an owned configuration root

**Before.** A Gemini console opened from the ADE was refused until a
`ralphy run --agent gemini` had run in that repo, because only the adapter can
write the owned root and its policy document. On 2026-10-01, one repo out of
ten on the Windows host had a root, and neither WSL repo had one. Every other
repo refused the console. The refusal also looked like a dropped connection,
which a separate fix closed: a refused launch now says why.

**Decision.** When the policy document is absent, the session route runs
`ralphy gemini prepare-root` in the repo's primary tree and then checks for the
document again.

- The subcommand calls the adapter's own preparation — the same function that
  a run and each one-shot call before their spawn. It writes the owned root,
  the settings, Ralphy's skills and the policy document, with the operator's
  imported `deny` rules. It reads the administrator's tier and stops if a
  control disables autonomy. It starts no model turn and no other child.
- The daemon calls it as it calls every other `ralphy` subcommand
  ([ADR-0036](./0036-workbench-daemon-integration-protocol.md) §2): a fixed
  argv, no client input, the shared command slots, and the reply deadline. The
  daemon still imports no adapter (ADR-0032 §10), and there is still one
  generator.
- It is **not a registry verb**. The browser cannot name it; it is one step of
  a session launch. It is **not run-lock-aware**
  ([ADR-0036](./0036-workbench-daemon-integration-protocol.md) §5): it writes
  only Ralphy's own root inside `.ralphy/`, with the bytes a run writes itself,
  and it touches no git, issue or label.
- **Still fail closed.** The gate keys on the file, not on the exit code. A
  failed subcommand, a timeout, or a success that wrote nothing all refuse the
  launch, and the refusal carries the subcommand's last output line. No Gemini
  child starts without the policy document.

**Security** ([ADR-0072](./0072-the-security-model.md)). The change adds a
protection where there was none to add: the console runs under the same policy
as a run. It passes no new environment variable to a child and stores no
secret. The subcommand runs with the daemon's child environment, which already
has the daemon token removed.

**Public API.** `ralphy-agent-gemini` gains one public function for the
subcommand to call. This amendment is the decision that adds it.

## Amendment 4 — 2026-10-28, a hook command that runs on every OS

Source: [docs/research/claude-hook-probes-2026-10-28.md](../research/claude-hook-probes-2026-10-28.md).
On Windows, every Claude hook Ralphy wrote failed for weeks in one setup,
the guard included, and nothing reported it (ADR-0059 and ADR-0072,
amendments of 2026-10-28). The cause was not the vendor: it was how Ralphy
wrote the command.

### C12 — How Ralphy writes a hook command

Every hook command Ralphy writes, for any vendor, follows these rules. They
apply to a run's settings file and to a console's.

1. **The program is `ralphy` itself, resolved once.** The process resolves
   its own binary when it starts, not when it writes a settings file: on
   Linux, `current_exe()` names `… (deleted)` once the file is replaced
   under a running process. The path has no `\\?\` prefix
   (`ralphy_proc_util::exe::running_exe`).
2. **No shell when the vendor allows it.** When the vendor accepts a
   program and an argument list, Ralphy uses it, and no shell reads the
   path: Claude Code's exec form (`command` and `args`), and the
   `exec`/`args` form a vendor such as the Copilot CLI documents. A vendor
   that accepts it only from some version on gets it only from that version
   on, measured, not read in a changelog: Claude Code from 2.1.139 (M2).
   The version is read by the process that writes the settings file (the
   daemon for a console, the run for its sessions), with a 5 second limit,
   and kept per resolved path and modification time of the vendor binary.
   Below the version, or when the version cannot be read, Ralphy writes the
   shell form and logs why.
3. **A shell form quotes the path for the shell that runs it.** The shell
   is the vendor's (Claude Code: Git Bash on Windows). The path is quoted so
   that a space, `$`, a backtick or a quote in it stays literal. A vendor
   with a field per OS (Codex `commandWindows`; Copilot `bash` and
   `powershell`) gets each field quoted for the shell of that OS.
4. **A shell form is not proven, so an unattended session refuses it.**
   Ralphy cannot be sure it runs the shell form in the same shell as the
   vendor, and a check that passes in another shell proves nothing. A check
   of a shell form reports "not checked"; a console is only warned, and an
   unattended session is refused unless the operator set the setting that
   allows it (ADR-0072 D6, amendment of 2026-10-28).
5. **The proof is the first hook event, not the vendor's settings.** An
   unattended session waits for its first hook event (Claude Code:
   `SessionStart`) before it sends the prompt, and a console is silent when
   no event arrives (ADR-0059 A2). Ralphy reads the vendor's switches that
   turn off all hooks (Claude Code: `disableAllHooks`, M4; the Copilot CLI
   documents the same key) only to name the cause, because the vendor
   resolves its settings in more places than Ralphy can follow.
6. **The daemon checks a console's hooks when it starts** (ADR-0059 A3),
   so the operator sees a failure before opening a console.

### C3 — sharpened: seen firing, from the file as Ralphy writes it, on each OS

Amendment 1 asks that a hook be seen firing in the headless path. It must
also be seen firing from the settings file **as Ralphy writes it**, on
Windows and on Linux or macOS, because the shell between the vendor and the
hook differs by OS. The finding records the vendor CLI's version and the
date.

### Wiring inventory — one more item

Tier 4 gains the agent's **state source** (ADR-0059 A1): a `hooks`,
`stream` or `none` arm in the daemon's match on `session::Agent`, and the
same answer in the adapter. A new vendor starts as `none`. It moves to
`hooks` or `stream` only with a finding in `docs/research/` that answers C3
for it, and with its own mapping table from vendor events to states,
pinned by a fixture the way ADR-0059 §5 pins Claude's.

## Amendment 5 — 2026-11-12, the Antigravity adapter

Source: [ADR-0086](./0086-antigravity-adapter.md) D9 and its
`## Wiring for the adapter`. Antigravity (`agy`) is the first vendor that
changes a rule of this ADR.

### C12 rule 4 — the first vendor exception

`agy` accepts a hook only as a shell command line (rule 2 has no exec form
for it), so an unattended `agy` session runs the shell form. This is allowed
for `agy` alone, because both of these hold:

1. **The guard fails closed.** A `PreToolUse` hook that fails, or answers
   anything but `{"decision":"allow"}`, denies the tool. *(No longer true from
   `agy` 1.5.25: a hook that fails lets the tool run. The exception now rests on
   item 2 alone, as ADR-0086, amendment of 2027-01-02, records.)*
2. **The proof turn closes rule 5.** Before the task, the adapter sends one
   fixed message with no task and waits up to 30 seconds for that session's
   `SessionStart` line in its status file. Without the line, the session
   ends as a fatal error of the run, unless the operator set
   `antigravity.run_without_guard_proof_i_understand_the_risk`. The daemon
   refuses that key (`LOCAL_ONLY_KEYS`): it is set only on the machine.

The program path is not quoted, because `agy` passes a quoted path to `cmd /c`
and the hook then fails. A path with a space or a shell character uses the
Windows short (8.3) form; with none, the session is refused and the message
names the path.

### Wiring inventory — drift found

- The seed `wb-seed-agents.js` no longer exists. The ADE takes its
  agent list from the daemon, so a new vendor has nothing to add there.
- Roster digit `8` is taken by Antigravity (`roster.rs`). The next vendor
  needs a new digit or a change of the roster scheme.
- The Tier 1 file list of `agy` is `lib.rs`, `command.rs`, `auth.rs`,
  `outcome.rs`, `usage.rs`, `tasks.rs`, `skills.rs`, `settings.rs`, `root.rs`,
  `catalog.rs`, `effort.rs`, plus `console.rs`, `session.rs`, `quota.rs` and
  `status.rs` for the proof turn and the console.
- The owned root is one per OS user, `<Ralphy data folder>/antigravity-root`,
  not one per workspace. The daemon and the CLI resolve it through
  `ralphy_proc_util::antigravity::owned_root`.
- The program is found by one shared locator,
  `ralphy_proc_util::antigravity::locate_agy`, because the daemon imports no
  adapter crate. The console gate writes the root through the hidden command
  `ralphy antigravity prepare-root` (Amendment 3).
- The state source is `hooks`: the map of the six `agy` events is in
  `agent_state/antigravity.rs`, pinned by
  `tests/fixtures/antigravity_agent_state_mapping.json`.

## Amendment 6 — 2026-11-12, the Gemini adapter is removed

Source: [ADR-0086](./0086-antigravity-adapter.md) D19. The `ralphy-agent-gemini`
crate and the `gemini` vendor are gone. Two passages of this ADR named Gemini as
the example of an owned configuration root; Antigravity is the example now.

- **Owned-root paragraph of Tier 4.** The vendor with an owned configuration
  root is Antigravity: `agy --gemini_dir=<root>`, with the hook and settings
  files written into the root. The root is one per OS user. When it is absent,
  the session route runs `ralphy antigravity prepare-root` and checks the root
  again. It still fails closed: a root that is still missing refuses the launch
  before `spec_for` and before any spawn. A console of a saved `gemini` session
  is refused with the removal message.
- **The layout pin.** The daemon no longer keeps its own copy of the root
  layout, so the pin test `the_gemini_root_layout_matches_the_adapters_own` is
  gone. The daemon and the CLI resolve the root through
  `ralphy_proc_util::antigravity::owned_root`, one function for both.
- **Roster digit.** Digit `8`, once Gemini's, is free. Antigravity takes `7`.

## Amendment 7 — 2026-12-03, the roster carries the adapter's mark

Source: issue #1142, the Consoles view of the ADE. Each row of that view
shows the adapter's mark, and the ADE keeps no list of vendors, so the mark
comes with the roster.

- **Tier 4 — one more item.** Each roster row the daemon serves on
  `GET /api/agents` carries a mark: the vendor logo as a one-color SVG, or a
  monogram letter when no free logo exists. The mark is chosen by an
  exhaustive `match` on `session::Agent`, beside `roster.rs::accelerator`,
  so a new variant does not compile until it has a mark.
- **Where a logo comes from.** A logo is a Simple Icons SVG (CC0), drawn in
  `currentColor`. It is a vendored file: the vendored manifest records its
  library, version, source and SHA-256, as for every vendored file under
  ADR-0072. A vendor with no free logo takes a monogram; no logo is drawn
  by hand. Amended 2026-12-09: when Simple Icons has no logo, the icon the
  vendor publishes on its own brand page may be vendored the same way,
  rewritten to the Simple Icons shape (one path, no fill, a title), and drawn in `currentColor` (Antigravity, the first case), and
  so may a one-color icon from Lobe Icons (MIT), in the same shape (Codex, Grok Build).
- **The demo seed.** `WB_SEED_ROSTER` may carry the mark too. It stays
  unpinned, as before: a vendor missing from it only shows no mark in the
  static demo.

## Amendment 8 — 2026-12-11, the plan quota read-out

Source: [ADR-0098](./0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md)
D2, issue #1117. A vendor whose CLI reports its plan quota gets a read-out.
The daemon links no adapter, so it runs `ralphy quota read <agent> --format
json` and reads the line that command prints. Four edit sites are new:

- **Tier 1 — `quota.rs`.** A vendor with a read-out has a `quota.rs` in its
  crate, with `pub fn read_quota`. It runs the vendor CLI with no shell and
  returns a `ralphy_core::quota::QuotaReading` or a `QuotaFailure`. It keeps
  only percentages, reset times, window lengths and group names: no text of
  the vendor reply. A vendor without a read-out has no such file.
- **Tier 3 — the arm of `ralphy quota read`.** `crates/ralphy-cli/src/quota.rs`
  has an exhaustive `match` on `CliAgent`. The arm of a vendor with a
  read-out calls its `read_quota`; every other arm prints `none`. A new
  variant does not compile until it has an arm.
- **Tier 4 — `has_quota`.** `roster.rs::has_quota` is an exhaustive `match`
  on `session::Agent`, beside `accelerator`. It gives the field `quota` of
  each row of `GET /api/agents`. It is `true` only for an agent whose arm
  in the CLI reads.
- **Tier 4 — the route `GET /api/quota`.** It answers the readings of the
  agents whose roster row has `quota: true`. A vendor needs no edit there.

## Amendment 9 — 2026-12-20, a home Ralphy owns for Kimi

Source: [ADR-0085](./0085-the-daemon-keeps-one-attention-list.md),
amendment of 2026-12-20, F6. Kimi is the second vendor whose console runs in
a folder Ralphy owns, after Antigravity (Amendment 5).

- **Tier 4 — the owned home.** `ralphy_proc_util::kimi` owns its path
  (`<Ralphy data folder>/kimi-home`), the hooks it writes, and the check
  `ralphy doctor` runs. The session route prepares it before each console;
  `session/spec/kimi.rs` gives it as `KIMI_CODE_HOME`.
- **Tier 4 — the state source.** The map of the Kimi events is in
  `agent_state/kimi.rs`. `HookVendor::Kimi` is in the daemon and in the CLI's
  `hook status`.
- **Tier 4 — the usage scan.** `StorePaths`, `RecoveryStores` and `KimiScan`
  have `kimi_owned_home`, so the sessions of a console count.
