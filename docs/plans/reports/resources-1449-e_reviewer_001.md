verdict: pass-with-fixes

# Reviewer gate: resources-1449-e (deep)

Reviewed range `985eecd81..4c12051ce`. One fresh Opus reviewer, one fix round (`253692cb7`).
The arbiter (the parent) sorted the findings. Every fix stayed in its finding's file, so there
was no re-review.

## Evidence

- The stamps `docs/plans/logs/resources-1449-e-stage-{1,2,3}.verified` were taken on the tree
  of HEAD (verify-all 3/3).
- `gate --fast` is green at 4c12051ce and again at 253692cb7.
- The Windows suite passed 5116 tests at 4c12051ce, and the doctests and `changelog --check` pass.
- After the fix: `ralphy-daemon` passed 2166 tests, the UI suite and oxlint pass, and the 8
  `machine::warnings` tests pass after `cargo fmt`.

## Checks

All 23 checks (C1.1–C1.9, C2.1–C2.10, C3.1–C3.5) have a green proof and a located assertion.
Before the fix, C2.4 did not test the OR of the end rule (F-1).

## Fault injection

The scratch worktree was refused, so each fault was put in this tree and the file was restored.

| # | Fault | Result |
|---|---|---|
| 1 | Hysteresis 500 → 400 | killed (C1.4) |
| 2 | Disk open rule `&&` → `\|\|` | killed (C2.3) |
| 3 | Disk end rule `\|\|` → `&&` | survived. After the fix it is killed by `a_disk_request_ends_when_only_one_limit_is_passed` |
| 4 | Linux filter keeps `/mnt/wsl/` | killed (C1.5) |
| 5 | The ADE sends `""` in place of `null` | killed (C3.3) |

## Findings and arbitration

| ID | Severity | Finding | Ruling | Result |
|---|---|---|---|---|
| F-1 | medium | C2.4 cannot tell the end rule's OR from AND | must-fix | test added, `red:` in `253692cb7` |
| F-2 | low | a volume with a total of 0 opens "0.0 GB free": an unknown shown as 0 | must-fix | logged once, skipped, `red:` in `253692cb7` |
| F-3 | low | `globals.d.ts`: the Spend doc comment sat above the new event | must-fix | moved in `253692cb7` |
| F-4 | low | the machine name comes from the daemon identity (`"host"` with none), not "else the host name" | nice-to-have | accepted (no new dependency); plan text to match |
| F-5 | low | an unknown memory reading drops the held level and restarts the 30 s count | nice-to-have | not fixed; an open request stays open |
| F-6 | low | `start_native()` in socket tests feeds the global `WARNINGS`; `api_attention/tests.rs:60` writes it | nice-to-have | not fixed; nextest runs one process per test |
| F-7 | low | "this daemon's group key is `local`" is in `wb-machine-store.ts:216` and `wb-fleet.ts:75` | nice-to-have | not fixed; for phase F, which owns the fleet view |

The FFI review found no defect: the Windows notification handle is created once and lives
for the whole process, the `getfsstat` buffer size is correct, and `statvfs` uses
`checked_mul`. The `%2F` id works with the dismiss route, the peer join and the ADE.
