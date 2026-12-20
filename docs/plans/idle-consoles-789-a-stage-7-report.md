# Stage 7 — ralphy console list, show and processes, and the doctor line — Post-stage report

**Backlog items:** ADR-0088 D2, D9
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-daemon/src/routes/api_consoles.rs` (new) — `GET /api/consoles` and `?id=<n>`. `consoles_body` resyncs
  and calls `sample_once` for each console, then fills `processes` from the registry. The body is
  `{"mode": <wire word or null>, "consoles": [<row>]}`; with `?id` the one row also has `"rows"`. An unknown id is 404.
- `crates/ralphy-daemon/src/routes.rs` — `mod api_consoles`, the glob re-export, `.merge(console_routes(shared))`.
- `crates/ralphy-cli/src/cli.rs` — `Console(console::ConsoleCommand)`, a visible command.
- `crates/ralphy-cli/src/console.rs` (new) — `list`, `show <console>`, `processes <console>`; `--format text|json`; the
  console is an id or a name; an unknown console prints one line on stderr and exits 2. The tests are inline.
- `crates/ralphy-cli/src/console/format.rs` (new) — the tables (memory as MB, CPU as seconds, `-` for unknown).
- `crates/ralphy-cli/src/doctor.rs` — `Tool::ContainerMode`, `MachineFacts.container_mode`, the line `container mode`
  (always present; `unknown` when the daemon does not answer; `none` when it starts consoles in no container);
  `pub(crate) use probe::read_daemon_json`.
- `crates/ralphy-cli/src/doctor/probe.rs` — `container_mode()` reads `/api/consoles`; `read_daemon_json` is `pub(crate)`.
- `crates/ralphy-cli/src/doctor/tests.rs` — `container_mode: None` in the literal; the pinned line list gains
  `container mode`.
- `crates/ralphy-cli/src/doctor/tests_container_mode.rs` (new) — the doctor proof (tests.rs is at the limit).

Outside the declared list (mechanical, see Deviations):

- `crates/ralphy-daemon/src/process_registry.rs` — removed the `dead_code` expectation of `sample_once` (called now);
  kept the one of `observe`. New `Registry::rows(id)` and `RowView` (the row and its `kind`).
- `crates/ralphy-daemon/src/session/manager.rs` — `container_mode()` and `registry()` accessors.
- `crates/ralphy-cli/src/main.rs` — `mod console;` and the `Command::Console` arm.

## Gate results

- `cargo fmt --all --check`: pass. `clippy -p ralphy-cli -p ralphy-daemon --all-targets --all-features -D warnings`: pass.
- `oversized --check`: pass. `complexity --check --base main`: pass.
- nextest, `console`, `doctor`, `api_consoles`, `help`, `golden`, `adr`, `host::checks`: 172 run, 172 pass.

## Acceptance criteria audit

- C7.1 `api_consoles_lists_the_mode_and_each_console` — pass; red: `"mode"` always null.
- C7.2 `api_consoles_gives_the_rows_of_one_console` — pass; red: `Kind::Work` shown as `"agent"` in `rows`.
- C7.3 `the_console_list_table_shows_memory_in_mb` — pass; red: bytes divided by 1000, not 1 048 576.
- C7.4 `an_unknown_console_exits_two` — pass; red: `UNKNOWN_CONSOLE = 1`.
- C7.5 `doctor_names_the_container_mode` — pass; red: `unknown` replaced by `none`.
- C7.6 — `console.rs`, `console/format.rs`: no ADR text. `cli.rs` already holds 19 `ADR-NNNN` code comments at
  `HEAD` (none in `--help` text), so the literal `assert_grep_zero` on `CLI_RS` cannot pass; my added lines cite none.

## Deviations from plan

- Three files outside the list (above), all forced: the registry needs a rows view with the kind, the route needs
  the manager's mode and registry, and `main.rs` must declare the module and run it.
- `each_tool_found_shows_its_version_and_nothing_is_missing` pinned the list of doctor lines; the new line is
  always present (the spec says `unknown`), so `container mode` joins that list. No assertion was weakened.
- `?id=<n>` keeps the `{"mode", "consoles": [...]}` shape with one console carrying `rows`, so the CLI reads one type.
- The console route reads this daemon only (no peers).

## Surprises / notes

- `observe` still has its `dead_code` expectation: its caller comes in Stage 8.
- The tests of the route use a fake `Members`; a live container needs the `ralphy` binary, which the daemon crate has not.

## Noticed, not touched

- `crates/ralphy-cli/src/cli.rs`: 19 `// ADR-NNNN` comments exist, so the plan's C7.6 grep over `CLI_RS` fails by itself.
