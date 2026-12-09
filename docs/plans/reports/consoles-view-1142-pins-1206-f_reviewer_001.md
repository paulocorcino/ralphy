pass-with-notes

## Reviewer verdict
Verdict: pass-with-notes. Every check (C1.1–C1.6, C2.1–C2.4) is proven; every recorded SHA-256
equals its `ci.yml` pin; the `release.yml` rewrite keeps a failing `daemon status` failing the step.

| id | proof | evidence | result |
|---|---|---|---|
| C1.1 | `tool_pins` ratchet | `crates/xtask/tests/ratchets/tool_pins.rs:41`; `ci.yml:24`; `steps.rs:311,328` | pass (stamp) |
| C1.2 | grep | `.github/workflows/ci.yml:32` `TYPOS_VERSION: "1.53.0"` | pass |
| C1.3 | grep | `crates/xtask/src/gate/steps.rs:196` `"html-validate@11.27.0"` | pass |
| C1.4 | grep | `crates/xtask/src/gate/steps.rs:212` `"stylelint@18.2.0"` | pass |
| C1.5 | full gate | Stage 1 stamps | pass (stamp) |
| C1.6 | SHA-256 recorded | research note :34-35 equal `ci.yml:25,33` | pass |
| C2.1 | `tool_pins` ratchet | `tool_pins.rs:43`; `ci.yml:44`; `steps.rs:345` | pass (stamp) |
| C2.2 | grep | `ci.yml:52` `SHELLCHECK_VERSION: "0.12.0"` | pass |
| C2.3 | full gate with shellcheck 0.12.0 | Stage 2 stamps; full gate green at HEAD | pass (stamp) |
| C2.4 | release notes | research note :73-82, SHAs :93-94 equal `ci.yml:45,53` | pass |

Findings (all info):
1. `.github/workflows/release.yml:256-266` — `status=$("$bin" daemon status)` + `grep -q <<<` keeps
   the failure under `set -e`, and removes a possible SIGPIPE false failure. Consequence accepted.
2. `.github/workflows/ci.yml:382` — the `no-changelog` label test now uses a here-string; same
   behavior in bash; no local test, the first labeled pull request checks it.
3. Commit `5d827d85` changes only verify scripts under `docs/plans/`; ruling agreed.
4. Scope holds: only the six target tools moved; no rule or baseline changed; no changelog fragment
   needed.

## Arbiter classification
| file:line | severity | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| release.yml:256 | info | nice-to-have | no | — | behavior kept |
| ci.yml:382 | info | nice-to-have | no | — | same behavior |
| 5d827d85 | info | nice-to-have | no | — | plan fix only |
| scope | info | nice-to-have | no | — | no defect |

## Fixes applied
None.

## Resolved by the parent
None open.

## Pending
None.
