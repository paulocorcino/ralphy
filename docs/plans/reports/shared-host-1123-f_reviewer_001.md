pass-with-fixes

## Reviewer verdict
First pass (light, diff 0465826b..242657f5): **fail**. Every check has a located assertion; the texts did not.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `crates/ralphy-daemon/tests/neighbor_warning.rs:118` `assert!(warning(&a).await)` | proven |
| C1.2 | `tests/neighbor_warning.rs:127` `assert!(!warning(&a).await)` | proven |
| C1.3 | `tests/neighbor_warning.rs:140` `assert!(!warning(&a).await)` | proven |
| C1.4 | `tests/neighbor_warning.rs:148` `noticed == [false, true, false, false, false]` | proven |
| C1.5 | no `hyper` or `/api/neighbor` in `routes/api_security.rs` | proven |
| C2.1 | `docs/DESIGN-SYSTEM.md` "Notice bar" row | proven |
| C2.2 | `ui-tests/wb-neighbor-bar.test.mjs:49` `shown() === true` | proven |
| C2.3 | `wb-neighbor-bar.test.mjs:58,63` `shown() === false` | proven |
| C2.4 | `wb-neighbor-bar.test.mjs:70` events `["workbench:security-open"]` | proven |
| C2.5 | `changelog.d/1130.md` `kind: security` | proven |

Points judged: C2.2 and C2.4 are each caught by a mutation (only the commit-body record was missing); the log
warning fires once per process, as the plan says; the search runs only on the open loopback policy; reading
`$store.connection.security.requireLogin` hides the bar when the login is turned on.

Findings (first pass):
1. `assets/ui/wb-neighbor-bar.part.html:2-3` (high): the bar and button texts were not the plan's fixed texts.
2. `routes/api_security.rs` `security_state_route` (high): the log line was not the plan's text and said the
   neighbor had no login, when it is this daemon that has none.
3. `wb-neighbor-bar.part.html:1` (medium): a long inline `style`; markup holds bindings only, and the spacing was not
   in the catalog.
4. Commits 242657f5, 638b8f18 (low, process): not every new test has a `red:` line in its commit body.
5. Stage 2 report (low): the `shell_modules.rs` pin edit, outside the file list, is justified.

Re-review (light, fix commit f9d532be): pass-with-notes. The texts match the plan word for word; the route logs the
const `NEIGHBOR_LOG_LINE`; the markup holds bindings only; the bar looks the same. Notes: in
`assets/ui/styles/06-consoles.css` `border-radius: 0 0 6px 6px` and `gap: 0.6rem` have catalog tokens
(`--radius-md`, `--space-6`), and the width `min(40rem, calc(100% - 2rem))` was not named in the catalog.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `wb-neighbor-bar.part.html:2-3` | high | must-fix | yes (contract: fixed UI text) | yes | replace the text |
| `routes/api_security.rs` log line | high | must-fix | yes (false message) | yes | replace the text |
| `wb-neighbor-bar.part.html:1` | medium | must-fix | yes (repo rule) | yes | move to a modifier class |
| commit bodies | low | nice-to-have | no | - | the mutations exist; history is not rewritten |
| stage 2 report | low | nice-to-have | no | - | justified consequence |
| `06-consoles.css` raw values (re-review) | low | must-fix (parent) | yes (catalog rule) | yes | two tokens and one catalog sentence |

## Fixes applied
- Commit f9d532be `fix(ade): the neighbor bar and its log line say the planned words`: the bar and button texts;
  `NEIGHBOR_LOG_LINE` in `neighbors.rs`, logged by `security_state_route`; tests "the neighbor bar says the planned
  words" and `the_neighbor_log_line_says_the_planned_words`; the inline style moved to `.build-notice.is-top` and
  `.build-notice.neighbor-bar` in `06-consoles.css`, with one sentence in the catalog.
- Commit 8cb17121 (parent) `fix(ade): the top notice bar uses the catalog's radius and spacing`:
  `var(--radius-md)`, `var(--space-6)`, and the width named in the "Notice bar" entry.
Gates after the fixes: both stage verify scripts green, UI tests, `gate --fast`, workspace suite 4040/4040,
doctests, `changelog --check`, `verify-all`. One run met the known flaky test
`a_console_opens_in_the_selected_checkout_and_says_so` (outside this phase); it passed alone and on the final run.

## Resolved by the parent
None open.

## Pending
None.
