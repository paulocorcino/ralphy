# Stage 1 — Serve each adapter's mark on the roster — Post-stage report

**Backlog items:** #1145
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-b.md

## Files changed
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/{claude,opencode,kimi,githubcopilot,cursor}.svg`:
  five icons copied byte-for-byte from the simple-icons 16.40.0 npm tarball.
- `crates/ralphy-daemon/assets/ui/vendor/manifest.json`: a `Simple Icons` library entry
  (npm `simple-icons`, version 16.40.0, tarball source, `license: CC0-1.0`, path and SHA-256
  of each file), placed before `Tabulator`.
- `crates/ralphy-daemon/src/roster.rs`: `pub enum Mark { Svg, Monogram }` (serde lowercase),
  `fn mark(a: Agent) -> Mark`, exhaustive, with `include_str!` through a local `icon!` macro;
  Codex is `C` and Antigravity `A`. `AgentRow.mark`. Unit test `every_agent_has_a_mark`.
- `crates/ralphy-daemon/src/tests/agents_repos.rs`: route test `the_agents_route_serves_each_mark`.
- `docs/WORKBENCH-BUILD-GUIDE.md`: the copied-from-upstream list names `simple-icons`.

## Gate results
- `cargo run -q -p xtask -- gate --fast`: pass.
- C1.1 `every_agent_has_a_mark`: pass. C1.2 `the_agents_route_serves_each_mark`: pass.
  C1.3 `vendored_files_match_the_manifest`: pass.

## Acceptance criteria audit
- [x] C1.1 Every roster row has a mark; Antigravity `A`, Codex `C`.
- [x] C1.2 `GET /api/agents` returns a `mark` object on each row.
- [x] C1.3 The five SVGs are in the manifest with matching SHA-256.

## Deviations from plan
None.

## Surprises / notes
- The manifest had no licence key before; the new entry adds `license`, which the manifest
  test ignores.
- Red mutations: Antigravity mapped to monogram `G` fails only the unit test;
  `#[serde(skip)]` on `mark` fails only the route test.
