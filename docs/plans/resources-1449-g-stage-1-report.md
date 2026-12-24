# Stage 1 — Which console holds a process, and the Belongs to rule — Post-stage report

**Backlog items:** #1456
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-g.md

## Files changed
- `crates/ralphy-daemon/src/process_registry/rows.rs` — `ProcessRow.start: Option<StartTime>`
  (`#[serde(skip)]`, so the reply keeps `created` only); `ProcessRow::is` compares `pid` and `start`.
- `crates/ralphy-daemon/src/process_registry.rs` — `Registry::console_of(pid, start) -> Option<SessionId>`
  answers from member rows (a row with no start never matches); the console's root key is
  `(pid, Option<StartTime>)`; `mod holder_tests;`.
- `crates/ralphy-daemon/src/process_registry/holder_tests.rs` (new) — C1.1, C1.2.
- `crates/ralphy-machine/src/cgroup.rs` (new) — `holder(text) -> Option<Holder>`, a pure parser of
  `/proc/<pid>/cgroup` (`Holder::Container(Container { engine, id })` with a 12-digit short id, or
  `Holder::Unit`); `Engine { Docker, Containerd, Podman }` with `word()`; `read(pid)` on Linux,
  `NotSupported` elsewhere.
- `crates/ralphy-machine/src/services.rs` (new) — `Services` (`of(pid) -> &[String]`), the pure builders
  `Services::windows((pid, name)…)` and `Services::coalitions(&[CoalitionMember], path_of)`;
  `read(&[(pid, parent)])`: Windows `OpenSCManagerW` + `EnumServicesStatusExW(SC_ENUM_PROCESS_INFO)`,
  macOS `proc_pidinfo(PROC_PIDCOALITIONINFO)` + `proc_pidpath` of the leader, Linux `NotSupported`.
- `crates/ralphy-machine/src/owner.rs` (new) — `of(pid) -> Known<String>`: Windows process token +
  `LookupAccountSidW`; Linux uid of `/proc/<pid>/` + `getpwuid_r`; macOS `PROC_PIDT_SHORTBSDINFO` uid +
  `getpwuid_r`. A refused process is `NotAllowed`.
- `crates/ralphy-machine/src/belongs_tests.rs` (new) — C1.3, C1.4, C1.5.
- `crates/ralphy-machine/tests/fixtures/belongs/` (new) — six hand-written cgroup texts (v1 docker, v2
  docker, v2 containerd, v2 podman, v1 unit, v2 `init.scope`), `windows-services.json` (Windows' own
  services only), `macos-coalitions.json` (Apple paths). Container ids are made up; no user names.
- `crates/ralphy-machine/src/lib.rs` — `pub mod cgroup; pub mod owner; pub mod services;`, test module.
- `crates/ralphy-machine/Cargo.toml` — `windows-sys` feature `Win32_System_Services` (the token calls use
  features the crate already had).
- `crates/ralphy-daemon/src/machine/belongs.rs` (new) — `enum BelongsTo { Console(SessionId),
  Container(Container), Service(Vec<String>), Unknown }` and `belongs_to(console, cgroup, services)`.
- `crates/ralphy-daemon/src/machine/belongs_tests.rs` (new) — C1.6.
- `crates/ralphy-daemon/src/machine.rs` — `mod belongs;`, test module.
- `crates/ralphy-machine/tests/probe.rs` — helpers `probe_services_on_this_machine` and
  `probe_owner_on_this_machine`, called by the one ignored test; no new `#[ignore]`.

## Gate results
- Proofs C1.1–C1.6: pass (each seen red alone under one mutation, listed in the commit body).
- `cargo nextest run -p ralphy-machine --locked --retries 2`: 29 passed, 1 skipped (the probe).
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2193 passed, 2 skipped; no retry.
- `cargo clippy -p ralphy-machine -p ralphy-daemon --all-targets -D warnings` (Windows): pass.
- `cargo clippy --target x86_64-apple-darwin -p ralphy-machine --all-targets -D warnings`: pass.
- `cargo clippy --target x86_64-unknown-linux-gnu -p ralphy-machine --all-targets -D warnings`: pass.
- `complexity --check --base main`, `oversized --check`, xtask ratchets `process_walk`,
  `skipped_tests`, `lint_expects`, `machine_reads`: pass.
- `gate --fast`: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C1.1 a member `(10, S)` gives its console; a second console is named too.
- [x] C1.2 pid 10 with another start gives `None`.
- [x] C1.3 six cgroup texts, v1 and v2: docker ×2, containerd, podman, a unit, nothing.
- [x] C1.4 a shared svchost PID gives its 3 services; an unknown PID and PID 0 give none.
- [x] C1.5 coalition members are named by the leader's path; a process alone gives none.
- [x] C1.6 8 cases: console > container > service (unit or Windows services) > unknown.

## Deviations from plan
- `crates/ralphy-daemon/src/process_registry/tests.rs` (consequence: the listed file's test module) —
  the fake container now sets `ProcessFacts.start` from its creation value, because `ProcessRow::is`
  compares `start`; `Fake`, `Fake::set` and `registry` are `pub(super)` so `holder_tests.rs` reuses them.

## Decisions
- **macOS coalition leader rule** — shape: the leader is the lowest PID among the members whose parent
  is not in the same coalition; `Services::coalitions` names every member of a coalition of two or more
  by the leader's path. Rejected: the earliest start time — `ralphy-machine` does not depend on
  `ralphy-proc-util` and has no `StartTime`; adding that dependency is a new edge between crates. Not
  measured on a Mac (the research file measured nothing there); the probe prints the result.
- **`services::read` takes `(pid, parent)` pairs** — the macOS read needs the list of processes, and
  walking it in `ralphy-machine` would break the walk ratchet; the daemon passes the pairs of
  `process::table()` (Stage 2). Windows ignores them.
- **`BelongsTo` carries data, not wire text** — `Console(SessionId)`, `Container(Container)`,
  `Service(Vec<String>)`; the `{kind, label, console?}` form and the console's label are Stage 2's,
  where the wire is built. `console_of` and `BelongsTo` carry `cfg_attr(not(test), expect(dead_code))`
  until Stage 2 calls them.

## Surprises / notes
- `ProcessFacts.start` is set by `container::process_facts` on all three systems, so the registry rows
  get their start with no other change.
- A cgroup text with both a container and a unit (v1 hybrid, `0::/system.slice/containerd.service`)
  gives the container: a container on any line wins over a unit.
- For Stage 2: the Linux service is `cgroup::read(pid)` → `Holder::Unit`; Windows and macOS read
  `services::read(...)` once per tick and ask `of(pid)` per row. `owner::of` is meant for the 10 rows.
