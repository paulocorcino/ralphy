# pass-with-fixes

Range `52f30ac08..0bee5bdb1`; fixes in `0761bb706`.

## Reviewer verdict

`pass-with-notes` (condensed by the parent). All 26 checks have a located assertion that targets the value the check names. No way
for a secret to leave, no call to a remote endpoint, no XSS and no leaked process was found. One fault was injected: two renamed
serde words left 69 of 69 tests green (finding 3).

## Arbiter classification

The parent classified the findings.

- 1, medium, `daemon/src/containers.rs`: Refresh repeats an old failure for up to 60 s. Defect; design choice: open.
- 2, medium/low, `containers/src/answer.rs`: "Not installed" for an engine that is closed after a search. Defect; mechanical: must-fix.
- 3, medium/low, `containers/src/state.rs`: no test links the words of the Rust enums to the page. Defect; mechanical: must-fix.
- 4, low, `wb-containers-setting.ts`: the setting reads every engine before it shows the switch. Defect; design choice: open.
- 5, low, `wb-containers-rail.ts`: the rail title is wrong after a load with the view off. Defect; same choice as 4: open.
- 6, low, `wb-containers-view.ts`, `wb-containers.ts`: two texts say something untrue. Defect; mechanical: must-fix.
- 7, low, `ui-tests/wb-containers.test.mjs`: two messages have no test. Mechanical: must-fix.

## Fixes applied

All in `0761bb706`; each new test was seen red alone (the lines are in the commit body).

- 2: `NotInstalled` becomes `stopped` for a found engine; a "not installed" row names its address.
- 3: the golden `api-containers--words.json` holds every word, and a UI test asserts the text of each.
- 6, 7: the two texts and the two tests.
- Hardening: `release_max_level_info` on the `log` crate. No test covers it, because it acts in release builds only.

## Resolved by the parent

- 1: the route takes `fresh=1`, which only the Refresh button sends. A plain read still reuses a search for 60 s.
- 4 and 5: the route takes `only=state`, which starts no search and calls no engine. The setting and the rail read it.
- The `max_level_info` feature is right for both profiles. It also removes the debug and trace lines of other libraries that use
  `log`.

## Pending

None.
