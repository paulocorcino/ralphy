# Lint tool research for #1132

Research date: 2026-12-03. Only the five versions named in the issue are adopted.

## Sources and artifacts

All target releases and artifacts exist. Rust 1.100.1 was installed with rustup,
including Clippy and rustfmt. The npm versions ran successfully on Windows.

- [Rust 1.100.1](https://github.com/rust-lang/rust/releases/tag/1.100.1)
  fixes an Iterator implementation inference regression.
- [oxlint 1.96.0](https://github.com/oxc-project/oxc/releases/tag/oxlint_v1.96.0)
  adds JSDoc template descriptions and Jest/Vitest padding rules, and fixes
  several existing rules and suggestions.
- [tsgolint 7.0.2009](https://github.com/oxc-project/tsgolint/releases/tag/v7.0.2009)
  fixes void checks on non-call expressions, recursive-array handling in template
  checks, and JSDoc cast handling. It also updates dependencies and its Go floor.
- [oxfmt 0.81.0](https://github.com/oxc-project/oxc/releases/tag/oxfmt_v0.81.0)
  changes Angular formatting, TOML parsing and extensionless README handling.
  Its TypeScript changes include negated conditions and comment placement.
- [HTML Validate 11.24.0](https://github.com/html-validate/html-validate/releases/tag/v11.24.0)
  deprecates positional Rule.report arguments and ignores foreign elements in
  no-unknown-elements. This repository runs the CLI with its existing rules.

The exact files fetched by the existing scripts were downloaded to
`target/stage7-research/`. SHA-256 was calculated over each complete archive with
PowerShell Get-FileHash, without changing a download recipe:

| Tool | Archive URL | SHA-256 |
| --- | --- | --- |
| oxlint | <https://github.com/oxc-project/oxc/releases/download/oxlint_v1.96.0/oxlint-x86_64-unknown-linux-gnu.tar.gz> | `267b10565670f459d33fcb9978800e404f4a1e2393061a513d83e2bbe4e57978` |
| oxfmt | <https://github.com/oxc-project/oxc/releases/download/oxfmt_v0.81.0/oxfmt-x86_64-unknown-linux-gnu.tar.gz> | `89872089d23a5dead28cccae65ebb3c370c2b4b32e75db43212b8e4730921d40` |
| tsgolint | <https://registry.npmjs.org/@oxlint-tsgolint/linux-x64/-/linux-x64-7.0.2009.tgz> | `c8343c10e1c5ac6ca883cd68d4a3a5c93f5c622d561de7724fe85cca1ad31f44` |

## Measured rule changes

Captured `cargo +VERSION clippy -q --locked -p xtask -- -W help` for Rust
1.100.0 and 1.100.1 in `target/stage7-clippy-{old,new}.txt`.
`drift.py diff clippy` reports 1106 -> 1106 rules: zero added, removed or changed.
`drift.py check clippy` accepts every name in Cargo.toml. The same Clippy reader
also recognizes 36 of the 37 names in the draft clippy-lints.txt argument list.
The remaining name is clippy::all, an aggregate accepted by the Clippy command
but absent from this help listing. The full gate exercises the draft as well.
The draft clippy.toml contains options, not a separate lint policy.

Captured `npx -y oxlint@VERSION --rules --format json` for 1.95.0 and 1.96.0 in
`target/stage7-research/oxlint-{old,new}.json`. `drift.py diff oxlint` reports
873 -> 886 rules: 13 added, zero removed or changed. The additions match the
release notes: jsdoc/require-template-description and each of these six rules
in both jest and vitest:

- padding-around-after-each-blocks
- padding-around-all
- padding-around-before-all-blocks
- padding-around-before-each-blocks
- padding-around-describe-blocks
- padding-around-expect-groups

`drift.py check oxlint` accepts every name in both .oxlintrc.json and the draft
oxlintrc.json. No new lint policy or debt baseline was enabled or changed.

## Formatting impact

Ran the gate command without --check:
`npx -y oxfmt@0.81.0 "crates/ralphy-daemon/assets/ui/*.ts"`.
It processed 249 files with the existing width 100 and LF settings.
`git diff -- crates/ralphy-daemon/assets/ui` was empty afterward. There are no
formatter-produced files and no formatter-only commit is needed. The breaking
changes for other file formats do not affect this configured target.

## Pin age and remaining drift

Ran `python docs/lint/scripts/drift.py age docs/lint/pins.txt` before and after
updating pins.txt, checking every listed tool against its configured registry.
The final run has age zero. The adopted Rust, oxlint, tsgolint and oxfmt pins
match the latest releases. The requested HTML Validate 11.24.0 exists, although
11.25.0 is now available. Other remaining updates are typos 1.52.2 -> 1.53.0,
shellcheck 0.11.0 -> 0.12.0 and stylelint 18.1.0 -> 18.2.0. They remain unchanged
because this delivery is limited to the five explicit target versions.
The age command exits 1 because shellcheck has a newer 0.x minor release;
this is a research signal, not a gate failure or a reason to expand scope.
All other listed tools are current according to that registry check.

Exact-version `rg --hidden` searches found active pins only in the declared
workflow, toolchain, gate, ratchet and lint record files. Historical lint
measurement records retain their original measured versions.

## Gate result and approved recovery

The first complete Stage 7 gate exited 1 only for the type-aware lint step.
The new tsgolint correctly rejected `void unreachable;` on non-call expressions
in wb-console-terminal-link.ts:304, wb-console-dormancy.ts:112 and
wb-console-spawn.ts:324. Each was an exhaustive-switch never guard.
Every other executed row passed, including 1738 UI tests, Windows nextest
(3657 workspace plus 297 xtask tests), and doctests. source-pins is the declared
full-mode skip. The complete initial run is recorded in
`docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-7-full-20261203-085059-179.log`.

Execution stopped at the original formatter-only scope boundary. The user then
explicitly authorized fixing these three guards and synchronizing the plan and
Stage 7 verifier. The final cleanup keeps each `const unreachable: never`
assignment and returns the value from an explicitly void callback/function.
The annotation also preserves the existing consistent-return policy. All
reachable paths retain their behavior. No lint suppression or debt change was
needed, and these three files are semantic cleanup, not formatter output.

The exact previously failed type-aware lint command passes after recovery.
The affected checks also pass: TypeScript, ordinary oxlint, oxfmt over all 249
configured TypeScript files, ast-grep, and 47 existing focused console tests.
The parent retains the already-green full gate rows and runs the final complete
end-to-end gate after this stage commit.
