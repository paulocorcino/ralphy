# Stage 3 - Render Markdown front matter as data - Post-stage report

**Backlog items:** #1136
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed
- `wb-viewer-render.ts:75`: reuse `splitFrontMatter` only in the rendered projection.
- `wb-viewer-front-matter.ts:4`: build literal source cells, retaining indented values and raw lines.
- `wb-viewer-render.test.mjs:62`: table-drive eight inputs through the real shipped marked parser.
- `docs/DESIGN-SYSTEM.md:224`: describe the existing Markdown table style and literal cells.
- `changelog.d/ade-fixes-1132-1137.md:4`: include metadata previews in the track capability.
- This report records the results and evidence paths.

## Gate results
- Workspace build passed: `cargo build --locked --workspace`, including a final rebuild.
- Stage verifier ran the focused suite and fast gate. The focused suite passed, 4/4.
- The initial fast gate completed with scoped encoding and lint failures. All other executed
  rows passed. The exact affected commands passed after fixes: oversized, editorconfig-checker,
  oxlint, oxlint-types, and lint-added. Passing evidence was retained as AGENTS.md requires.
- Final complete UI suite passed: 1,736 tests, zero failures, 91.3 seconds.
- Type check, format, duplication checks, 297 ratchets and 220 source pins passed.
  Workspace tests and doctests were skipped by the declared fast mode.
- Red alone: changing `marked.parse(split ? split.body : content)` to `marked.parse(content)`
  failed the new metadata regression because the header became a Markdown heading.
  The complete UI suite under that mutation had 1,735 passes and exactly that one failure.
  The mutation was reverted before final verification.
- Scratch Chromium passed all eight rendering cases with shipped marked and DOMPurify.
  The complete and unclosed fixtures also passed preview Find, source Find, Edit,
  unchanged Save and exact file-byte comparison.
- Whitespace passed; editorconfig was checked again after this report was written.

## Acceptance criteria audit
- [x] Complete metadata appears as a table above the rendered body.
- [x] Metadata values stay literal, including markup, Unicode, quotes, colons and line breaks.
- [x] Malformed and non-field lines remain visible; no YAML semantics are inferred.
- [x] LF, CRLF and closing delimiters at EOF reuse the existing notes delimiter rule.
- [x] Unclosed headers remain ordinary Markdown.
- [x] Metadata adds no outline heading, while the body heading remains in the outline.
- [x] Preview Find includes metadata; source Edit, Find and Save retain the complete file.

## Deviations from plan
No mutation scope changed. The new regression extends the existing registered render test,
so no separate test file or index import was needed. The dependency-free Node suite uses
real marked and a sanitizer boundary observer; it proves the HTML passed to the sanitizer,
not DOMPurify safety. The scratch browser supplies the actual DOMPurify and DOM assertions.
No coauthor trailer was added because no executor identity was supplied, as directed by the parent.

## Surprises / notes
The new Unicode fixture initially used Windows-1252 bytes. It was corrected to UTF-8;
all subsequent writes explicitly selected UTF-8 and LF. The lint fixes use `replaceAll`
with a literal CRLF string and move test helpers out of the test callback.

Evidence: initial verifier logs are in `docs/plans/logs/` with the stage-3 prefix.
Final build, UI suite, added-lines lint and mutation evidence are in
`.ralphy/stage-3-build-final.log`, `.ralphy/stage-3-ui-final.log`,
`.ralphy/stage-3-lint-added.log`, and `.ralphy/stage-3-mutation-suite.log`.
The reproducible scratch-browser helper and results are `.ralphy/stage-3-browser.py`
and `.ralphy/stage-3-browser.log`; its screenshot is
`.ralphy/screenshots/stage-3-front-matter.png`. The helper uses temporary fixture and
store directories and stops its owned daemon through its process handle.
