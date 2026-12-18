# Stage 8 — The observe-only survey: ralphy console survey — Post-stage report

**Backlog items:** ADR-0083 D17, ADR-0088 D9
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

Declared:

- `crates/ralphy-daemon/src/process_registry/observers.rs`: `pub(crate) mod survey;`.
- `crates/ralphy-daemon/src/process_registry/observers/survey.rs` (new): the setting `[consoles] survey`
  in `daemon.toml` (`enabled`, `set_enabled`, off when absent); `resume` at daemon start; `Survey`
  (on `SessionManager`) holds an `ObserverGuard` (totals, every 60 s) and the writer task while on;
  the writer appends one line per console with a container to
  `<store>/console-survey/<YYYY-MM-DD>.jsonl` (UTC day, owner-only folder and file) and, on the
  first minute of each day, deletes files dated more than 30 days back. Tests C8.1 to C8.3 inline.
- `crates/ralphy-daemon/src/routes/ws_command.rs`: `mod survey_verbs;` and its dispatch line
  (now 498 lines).
- `crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs` (new): `consoles.survey` with
  `{"on": bool}` (writes the setting, then starts or stops the survey) and `consoles.survey.status`;
  both reply `{"status":"ok","on":bool,"dir":"<store>/console-survey"}`. Test C8.5 inline.
- `crates/ralphy-cli/src/console.rs`: the `survey` subcommand and its dispatch arm.
- `crates/ralphy-cli/src/console/survey.rs` (new): `survey on|off|status|summary [--days N]`
  (default 7); `on` and `off` exit 2 when `RALPHY_CONSOLE_ID` is set; the summary reads the files
  of the last N UTC days: consoles per agent, median and 90th percentile (nearest rank) of memory
  and commit per console-minute, the percent of console-minutes with a work process, and the idle
  periods of 1, 4 and 24 hours or more. Tests C8.4 and C8.6 inline.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`: `Status: accepted`.
- `docs/ARCHITECTURE.md`: the process-registry row says built; the per-process detail of a
  peer's console and the push stay planned.
- `changelog.d/789-process-registry.md` (new): `kind: feature`, `topic: consoles`.

## Gate results

See the parent's return message: fmt, clippy (`-p ralphy-daemon -p ralphy-cli`, all targets and
features), oversized, complexity, changelog check, and the six proofs in one nextest run.

## Acceptance criteria audit

- C8.1 `the_survey_holds_an_observer_while_on`: pass.
- C8.2 `a_survey_line_has_its_keys`: pass.
- C8.3 `old_survey_files_are_deleted`: pass.
- C8.4 `the_survey_verbs_are_refused_inside_a_console`: pass.
- C8.5 `the_survey_verb_wants_a_boolean`: pass.
- C8.6 `the_survey_summary_of_a_fixture`: pass.
- C8.7 ADR-0088 `Status: accepted`: pass.
- C8.8 `xtask changelog --check`: pass.

Each new test was seen red under one mutation (listed in the commit body).

## Deviations from plan

Mechanical changes outside the file list, each forced by a listed change:

- `crates/ralphy-daemon/src/process_registry.rs`: the `cfg_attr(not(test), expect(dead_code))` on
  `Registry::observe` removed (approved); `survey` re-exported; a `Registry::io_bytes(id)` accessor
  for the `io_bytes` key of the line (the summary block of a row has no I/O, and the One-way door
  forbids changing that block).
- `crates/ralphy-daemon/src/session/manager.rs`: a `survey: Survey` field, its accessor, and
  `registry()` returns `&Arc<Registry>` (`observe` takes `self: &Arc<Self>`).
- `crates/ralphy-daemon/src/routes.rs`: one `survey::resume` line after the router state is built,
  so a survey the operator left on starts again with the daemon, and its `use` line.
- `crates/ralphy-daemon/src/dispatch/verb.rs`, `dispatch/verb/all.rs`, `dispatch/verb/class.rs`,
  `dispatch/argv.rs`: the two verbs `ConsolesSurvey`, `ConsolesSurveyStatus` (Native, no argv).
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the two verbs in the effect-class test; the verb
  counts 86 to 88 (an inventory count, not a limit).
- `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json`: the failures
  `survey-bad-options` and `survey-setting-not-saved`, as `quota.enable` has.

The verify script's `assert_only_files_touched` lists only the declared files, so it fails on
these until the parent adds them.

## Decisions

- **Survey file day is UTC.** Shape: `<YYYY-MM-DD>.jsonl` named for the UTC day of `at`.
  Rejected: the local day — a change of time zone or summer time would split or merge days, and
  the daemon (a service) and the CLI may not share the zone.
- **`kind` is the session kind** (`agent` or the free console's kind), **`state` is the agent's
  hook state** (`agent_state.state`, `null` with none), **`idle_s` is `at - last_activity`**
  (`null` when unknown). A console with no container writes no line.
- **Summary statistics are per console-minute** (one value per line), percentile by nearest rank.
  An idle period ends where `idle_s` goes down or the console's lines end.

## Surprises / notes

- `jiff` in this workspace is built without its time zone database: `Timestamp::to_zoned` does
  not exist; `jiff::tz::Offset::UTC.to_datetime(..)` does.
- The writer and the observer both tick every 60 s on separate timers, so a line may carry a sample
  up to one minute old.

## Noticed, not touched

- Nothing.
