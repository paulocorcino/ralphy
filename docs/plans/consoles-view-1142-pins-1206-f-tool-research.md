# Lint tool research for #1206, Stage 1

Research date: 2026-12-09. Only the four versions named for this stage are adopted:
oxlint 1.97.0, typos 1.53.0, html-validate 11.27.0 and stylelint 18.2.0.

## Sources

All four target releases exist.

- [oxlint 1.97.0](https://github.com/oxc-project/oxc/releases/tag/oxlint_v1.97.0),
  published 2026-12-07. It adds three JSDoc rules (see below), fixes several
  existing rules (jsdoc, no-unused-vars, use-isnan, prefer-at, react) and skips
  non-regular files when it collects lint paths.
- [typos 1.53.0](https://github.com/crate-ci/typos/releases/tag/v1.53.0),
  published 2026-12-01. It updates the dictionary (November 2026 changes).
- [html-validate 11.27.0](https://gitlab.com/html-validate/html-validate/-/blob/master/CHANGELOG.md),
  published on npm 2026-12-06. 11.25.0 restricts `<option>` content; 11.26.0
  makes `<button>` form attributes and `tabindex` descendants stricter; 11.27.0
  adds the rules `aria-allowed-attr` and `no-deprecated-aria-attr`, and
  `no-unknown-attributes` now checks `aria-*` attributes.
- [stylelint 18.2.0](https://github.com/stylelint/stylelint/releases/tag/18.2.0),
  published 2026-12-02. It fixes four bugs and adds no rule.

## Artifacts (sha256 table)

The archives the existing scripts fetch were downloaded to `target/s1r/` with the
same URLs as `fetch-oxlint.sh` and `fetch-typos.sh`. SHA-256 was computed with
`sha256sum`, and each digest matches the `digest` GitHub publishes for the asset.
No download recipe changed. html-validate and stylelint run through `npx` by
version and have no checksum pin.

| Tool | Archive URL | SHA-256 |
| --- | --- | --- |
| oxlint 1.97.0 | <https://github.com/oxc-project/oxc/releases/download/oxlint_v1.97.0/oxlint-x86_64-unknown-linux-gnu.tar.gz> | `4bec99880b5826776df4e1bf46f51c80258bd4807281e4bd6a0dba4212dbcef2` |
| typos 1.53.0 | <https://github.com/crate-ci/typos/releases/download/v1.53.0/typos-v1.53.0-x86_64-unknown-linux-musl.tar.gz> | `e9f7ad767336661a22b4977e929bdb8fef3d3d1ddb630e0cace651058e762681` |

## Measured rule changes

oxlint: captured `npx -y oxlint@VERSION --rules --format json` for 1.96.0 and
1.97.0 (run outside the repo: inside a git-ignored folder the command prints a
"no files" report instead of the list). `drift.py diff oxlint` reports
886 -> 889 rules: 3 added, zero removed or changed:

- jsdoc/no-bad-blocks
- jsdoc/require-asterisk-prefix
- jsdoc/require-hyphen-before-param-description

`drift.py check oxlint` accepts every name in `.oxlintrc.json` and in
`docs/lint/lint-drafts/oxlintrc.json`. No new rule was turned on.

typos and stylelint: drift.py has no reader for them. The release notes add no
rule.

html-validate: drift.py has no reader. The two new rules are `error` in the
`html-validate:recommended` preset that `.htmlvalidate.json` extends, so the new
version runs them with no config change. The full gate result below shows
whether they report anything.

## Gate result

The full local gate `cargo run -q -p xtask -- gate` exited 0 with every row ok
(source-pins is the declared full-mode skip). html-validate 11.27.0 and its new
preset rules, stylelint 18.2.0, typos 1.53.0 and oxlint 1.97.0 (plain and
type-aware) report no finding, so no code, config or `_typos.toml` change was
needed. oxfmt was not raised; no format delta.

# Stage 2: oxfmt 0.82.0 and shellcheck 0.12.0

Research date: 2026-12-09.

## Sources

- [oxfmt 0.82.0](https://github.com/oxc-project/oxc/releases/tag/oxfmt_v0.82.0)
  (tag `oxfmt_v0.82.0`), published 2026-12-07. No breaking change is listed.
  Formatter changes that can touch TypeScript: ambient module attributes are
  printed like import attributes, JSDoc rest types get parentheses, comments
  after a JSDoc cast stay outside its parens, LS / PS stay as written. The rest
  is HTML/Angular, CSS/Less, YAML, Markdown and performance.
- [shellcheck 0.12.0](https://github.com/koalaman/shellcheck/releases/tag/v0.12.0),
  published 2026-12-03 (changelog date 2026-12-02). Changes that can report
  new sites: new checks SC2336 (`cp -r`), SC2337 (`grep -q` under pipefail),
  SC2338 (optional), SC2339/SC2340/SC2341/SC3426 (exit/return values); wider
  SC2024/SC2232, SC2114/SC2115, SC2236/SC2237; SC3003 removed; SC2312 now
  accepts `cmd || echo`. EditorConfig `shellcheck.*` keys are now read.

## Artifacts (sha256 table)

Downloaded to `target/s2r/` with the URLs of `fetch-oxfmt.sh` and
`fetch-shellcheck.sh`; `sha256sum` matches the `digest` GitHub publishes.

| Tool | Archive URL | SHA-256 |
| --- | --- | --- |
| oxfmt 0.82.0 | <https://github.com/oxc-project/oxc/releases/download/oxfmt_v0.82.0/oxfmt-x86_64-unknown-linux-gnu.tar.gz> | `5986c149588d6d2023a735767d8acf0d518112b7c5e5de3e14dba32453b2e609` |
| shellcheck 0.12.0 | <https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.x86_64.tar.xz> | `28827970d4166f58329182a0593f506ea54b40e34f18414ff43392baff9dc754` |

`fetch-shellcheck.sh` reads the version and digest from the `ci.yml` env, so
it did not change.

## Measured result

- `npx -y oxfmt@0.82.0 'crates/ralphy-daemon/assets/ui/*.ts'` (write mode)
  changed no file: no format commit.
- shellcheck 0.12.0 (Windows release zip) over the 10 tracked `.sh` files:
  exit 0, no finding.
- actionlint, which runs the `shellcheck` on `PATH` over each `run:` step,
  found 4 new SC2337 sites (`grep -q` at the end of a pipe under
  `pipefail`): 1 in `ci.yml` (the `no-changelog` label check) and 3 in
  `release.yml` (the macOS `daemon status` checks). Each now reads a
  here-string; the `daemon status` output goes through a variable first, so
  its exit code still fails the step.
- `drift.py age docs/lint/pins.txt`: every tool current, research not required.
