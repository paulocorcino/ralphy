pass-with-fixes

# Reviewer gate: resources-1449-c (deep)

Diff range `d3a90c6a4..2117a44b3`. Reviewer: fresh subagent, Opus, deep (fault injection in the scratch worktree
`C:\Dev\ralphy\worktrees\review-1449c`, removed after). The arbiter classification was done by the parent; the fix
round by a Sonnet subagent.

## Reviewer verdict

**pass-with-notes.** All 30 checks are green at HEAD 2117a44b3 (the five stamps hold tree `897a9777`, the HEAD
tree). Each has a located assertion aimed at the value it names. All five mutants were killed. Every one-way door
and program invariant is honoured.

### Check table

| Check | Evidence (`file:line`, assertion) | Result |
|---|---|---|
| C1.1 | `crates/ralphy-machine/tests/readings.rs:31` `cpu.busy == Some(25.0)`; `:32-36` cores `[0,0,100,0]` | pass |
| C1.2 | `readings.rs:55-63` `Ok(Memory{used: 28_053_684_224, total, commit: Some(..), swap: None})` | pass |
| C1.3 | `readings.rs:84` `linux::meminfo(&without) == Err(Unknown::Failed)` | pass |
| C1.4 | `readings.rs:106-114` `used 11_190_272_000 … swap: Some((1 GiB, 2 GiB))` | pass |
| C1.5 | `readings.rs:128` `first.busy == None`; `:135-136` second busy in 0..=100 | pass |
| C1.6 | `crates/xtask/tests/crate_dependencies.rs` `each_forbidden_edge_is_reported`: `ralphy-machine -> ralphy-time`, `ralphy-cli -> ralphy-machine` | pass |
| C1.7 | `crates/xtask/tests/ratchets/machine_reads.rs:44-50` planted `Command::new` and `cmdline` reported; `:59` the crate has none | pass |
| C1.8 | `deny.toml:87` `{ crate = "sysinfo", reason = … }` | pass |
| C2.1 | `crates/ralphy-daemon/src/machine/tests.rs:59-62` `hour.len() == 720`, last point newest | pass |
| C2.2 | `machine/tests.rs:73` `day().count() == DAY_POINTS`; `:84` `(mean, peak) == (40.0, 90.0)` | pass |
| C2.3 | `machine/tests.rs:92` `calls == 12` after 60.5 s paused | pass |
| C2.4 | `machine/tests.rs:114-115` `memory == Null`, `unknown.memory == "not_allowed"` | pass |
| C3.1 | `crates/ralphy-daemon/tests/mux/machine.rs:42-47` frame within 1 s, one entry, `local`, `live` | pass |
| C3.2 | `tests/mux/machine.rs:79` `Closed{reason: "refused"}` | pass |
| C3.3 | `src/mux/kinds/machine.rs:116` `golden::check("machine-meter", …)` | pass |
| C3.4 | `src/mux/kinds.rs` row `("machine", Some(ChannelKind::Machine))` | pass |
| C3.5 | `tests/mux/machine.rs:61` `second_at >= first_at + 4_000` | pass (note 8) |
| C4.1 | `ui-tests/wb-machine-meter.test.mjs:73-74` `height: 37%`, `height: 38%`, title `CPU 37 % · Memory 6.0 of 16.0 GB` | pass |
| C4.2 | `wb-machine-meter.test.mjs:85,87` `is-warn`, `is-high` | pass |
| C4.3 | `wb-machine-meter.test.mjs:98,108` open then closed; `:117-120` under the header | pass |
| C4.4 | `wb-machine-meter.test.mjs:130-139` `is-unknown`, "—" with the reason | pass |
| C4.5 | `wb-machine-meter.test.mjs:146,148` one `machine` channel, `level == "meter"` | pass |
| C4.6 | `wb-machine-meter.test.mjs:154-156` the local header with no project and no peer | pass |
| C5.1 | `docs/research/host-resources-0107/windows.md:238` "0.0022 % of one core" | pass |
| C5.2 | `changelog.d/1452.md:2` `kind: feature` | pass |

### Fault injection

| # | Surface | Mutation | Proof | Result |
|---|---|---|---|---|
| M1 | CPU busy-share math | `crates/ralphy-machine/src/cpu.rs:60` busy `+1` | `linux_cpu_busy_share_of_two_readings` | killed |
| M2 | meminfo parser branch | `parse/linux.rs:53` missing `MemAvailable` → `unwrap_or(0)` | `meminfo_without_available_is_unknown` | killed |
| M3 | history ring bound | `machine/history.rs:93` `> HOUR_POINTS + 1` | `the_hour_holds_720_points_at_5_s` | killed |
| M4 | channel level check | `mux/kinds/machine.rs:24` `_ => Some(Level::Meter)` | `a_machine_open_with_an_unknown_level_is_refused` | killed |
| M5 | bar level thresholds | `wb-machine-store.ts:78` `WARN_AT = 86` | "a high value colors its bar" | killed |

Scope matches the plan, the three parent rulings and each report's Deviations. FFI: every `unsafe` block has
`#[expect(unsafe_code, reason)]` and `// SAFETY:`; buffer sizes are right; error paths map to `Unknown`. The
channel's `watch` coalesces readings; the task ends when the frames channel closes; the read runs under
`spawn_blocking`. ADE: one channel per page, no `any`, no cast, no `innerHTML`, tokens only.

### Findings (all low; none blocking)

1. `crates/ralphy-machine/src/parse/linux.rs:56` (and `parse/macos.rs:44`) — a machine with no swap gets
   `swap: Some((0, 0))`, so the summary shows "Swap 0 %, 0.0 of 0.0 GB"; `Memory`'s doc says `None` is a part the
   system does not have; brushes the "never 0" rule.
2. `crates/ralphy-machine/src/sys/macos.rs:89-94` — the `kern_return_t` of `vm_deallocate` is discarded.
3. `crates/ralphy-machine/src/sys/windows.rs:21-26` — a failed per-core `NtQuerySystemInformation` also loses the
   total; on more than 64 logical CPUs the per-core list covers only the current processor group.
4. `crates/ralphy-daemon/src/sampler.rs` `run(self: Arc<Self>)` with `machine.rs:66` `hold_forever` — dropping
   `Machine` does not stop the 5 s read; each test `Ctx` (`mux/socket/read/tests.rs:47`) starts a native loop.
5. `docs/ARCHITECTURE.md:261` — the row says "(built)" but its read-path and update columns describe what phase D
   and the `detail` level build.
6. `changelog.d/1452.md:6` — "Each machine header shows its CPU and memory" is true only for the local header
   until phase D.
7. `docs/plans/resources-1449-c.md:964` — the C5.1 regex fails a cost of 0.01 % or more, still within budget.
8. `tests/mux/machine.rs:61` — nit: C3.5 asserts at least 4 s, not 5 s, and allows up to 8 s.
9. `crates/ralphy-machine/tests/readings.rs:117` — nit: C1.5 does a live native read in the normal suite.

## Arbiter classification

| `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `parse/linux.rs:56`, `parse/macos.rs:44` (1) | low | must-fix | yes | yes | A meaningless 0 row on the page; one answer: total 0 → `None`; both files in Stage 1's list |
| `sys/macos.rs:89-94` (2) | low | open | yes | no | What to do with a failed free (log, ignore with reason) is a choice; the crate has no logger |
| `sys/windows.rs:21-26` (3) | low | open | yes | no | Keeping the total on a per-core failure, and processor groups, are design choices |
| `sampler.rs` / `machine.rs:66` (4) | low | nice-to-have | no | — | One router per daemon; tests only |
| `ARCHITECTURE.md:261` (5) | low | nice-to-have | no | — | Phase D and F build what the row describes |
| `changelog.d/1452.md:6` (6) | low | nice-to-have | no | — | True once phase D ships; the program releases them in order |
| `resources-1449-c.md:964` (7) | low | nice-to-have | no | — | Plan text; the check passed |
| `tests/mux/machine.rs:61` (8) | nit | nice-to-have | no | — | Test strength |
| `readings.rs:117` (9) | nit | nice-to-have | no | — | The plan defines C1.5 this way |

## Fixes applied

- **Finding 1** — `baacbc4b0 fix(machine): a machine with no swap reads as no swap (#1452)`.
  `parse/linux.rs` `meminfo`: the swap arm has the guard `if swap_total > 0`; `parse/macos.rs:44`:
  `swap: (swap.total > 0).then_some((swap.used, swap.total))`. Tests `meminfo_with_no_swap_has_no_swap_part` and
  `macos_with_no_swap_has_no_swap_part` in `tests/readings.rs`, each red alone under its own mutation. The ADE
  already hides a null swap row (`wb-machine-store.ts` `amountRow`). Re-gated at `baacbc4b0`: Stage 1 verify
  17/17 (with `gate --fast`), Windows suite 5098 passed, doctests ok, `changelog --check` ok, `verify-all` 5/5.

## Resolved by the parent

- **Finding 2 — is the ignored `vm_deallocate` result a human-stakes defect?** No. A failure can only leak the
  small `host_processor_info` buffer of one read; no data is lost and nothing is shown wrong. It stays a
  follow-up: phase F adds macOS disks to the same file and can give it a logged or reasoned handling.
- **Finding 3 — is the Windows per-core/total coupling a human-stakes defect?** No. When the call fails, CPU
  reads as unknown ("—" with a reason), never a wrong number; machines with more than 64 logical CPUs are outside
  today's fleet. Follow-up for the operator: read the total from `GetSystemTimes` alone when the per-core call
  fails, and per group with `GetLogicalProcessorInformationEx` if large machines join the fleet.

## Pending

None.
