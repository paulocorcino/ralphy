pass-with-notes

## Reviewer verdict
Verdict: pass-with-notes. Every check has a located assertion; the five vendored SVGs match the
manifest (recomputed with `sha256sum`); the wire shape is `{"svg": …}` / `{"monogram": …}` from
`#[serde(rename_all = "lowercase")]` on `Mark`, as the plan's Context says.

| id | proof | file:line evidence | result |
|---|---|---|---|
| C1.1 | `every_agent_has_a_mark` | `crates/ralphy-daemon/src/roster.rs` ~151–160: `Mark::Monogram("A")`, `Mark::Monogram("C")`, `svg.starts_with("<svg")`, one letter | pass |
| C1.2 | `the_agents_route_serves_each_mark` | `crates/ralphy-daemon/src/tests/agents_repos.rs` ~44–57: `row["mark"].as_object()`, codex `{"monogram":"C"}` | pass |
| C1.3 | `vendored_files_match_the_manifest` | `crates/ralphy-daemon/src/tests/vendor_manifest.rs:81` `assert!(problems.is_empty())` | pass |
| C2.1 | "a row shows its adapter logo" | `ui-tests/wb-consoles-view-mark.test.mjs:44-45` | pass |
| C2.2 | "a row shows the monogram" | same file :50–51 | pass |
| C2.3 | "a row without a mark shows the terminal icon" | same file :55–59 | pass |
| C2.4 | "the mark svg is sanitized" | same file :62–65; `wb-consoles-view-mark.ts:38` `DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true } })` | pass |
| C2.5 | `assert_grep_zero` | `docs/plans/consoles-view-1142-pins-1206-b-verify-stage-2.py:30` | pass |

Rulings judged: Codex monogram `C` fits ADR-0040 amendment 7; `wb-api.ts` and the peer pin (version 6
kept, optional field) are consistent; the SVG reaches the DOM by one path, `paintMark`, which sanitizes
before `setSanitizedSvg`; the monogram is written as `textContent`.

Findings:
- F1 (low) `ui-tests/wb-consoles-view-mark.test.mjs:63` — C2.4 stands DOMPurify in with a regex; it
  proves the call, not the real library's output.
- F2 (info) `crates/ralphy-daemon/src/tests/agents_repos.rs:50` — `m.len() == 1` counts bytes; fine for
  ASCII monograms.
- F3 (info) `wb-consoles-view.ts` `rows()` — `windows.find` per row; negligible at today's counts.

## Arbiter classification
| file:line | severity | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| wb-consoles-view-mark.test.mjs:63 | low | nice-to-have | no | — | the call is proven; DOMPurify is vendored and trusted |
| agents_repos.rs:50 | info | nice-to-have | no | — | monograms are ASCII; C1.1 counts chars |
| wb-consoles-view.ts rows() | info | nice-to-have | no | — | no measured cost |

## Fixes applied
None.

## Resolved by the parent
None open.

## Pending
None.
