# AGENTS.md

Operational guide for agents working **on Ralphy's own codebase**. It holds the
rules an agent gets wrong without being told, and it points to the documents
that hold the details. When a rule here and its source document disagree, the
source document is correct — fix this file in the same change. For the gate,
the source is `.github/workflows/ci.yml` and the test jobs of
`.github/workflows/release.yml`, and they win over any ADR or doc.

- **[docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)** — the architecture map:
  the owner of each fact, who may call whom, and where an outside product or
  platform may be used. Its §1 names the section each kind of change needs;
  read that section, not the whole file. Read its fact index (§7) before you
  add an outside call
  (`gh`, an HTTP API, a vendor CLI), a new path between browser, daemon and
  CLI, a watcher or timer, a new panel or other place in the ADE that
  shows a fact, or a second computation of a fact the product already knows.
  Get the fact from its owner. Its §4 is the map of crates.
- **[ADR-0072](./docs/adr/0072-the-security-model.md)** — the security
  model: trust zones and the premises every change keeps. Read it before you
  add a vendor CLI flag, an environment variable passed to a child, a secret,
  a setting that turns a protection off, or a vendored library.
- **[CONTEXT.md](./CONTEXT.md)** — the ubiquitous language. Every domain term
  (run, queue label, adapter, planner/executor, event sink…) is defined there.
  Use these words and only these words. Before you name a new type, module,
  flag, or term a user sees, search it for the word: each term starts a line
  as `**Term**:`. Read the whole file only to learn the domain.
- **[docs/adr/](./docs/adr/)** — architecture decisions. Read the relevant ADR
  before you change or add a boundary between crates. A boundary that no ADR
  covers needs an ADR before any code, and the change is probably in the wrong
  place. A new ADR starts from [docs/adr/TEMPLATE.md](./docs/adr/TEMPLATE.md).
- **[docs/BUILDING.md](./docs/BUILDING.md)** — build, CI workflows, releases.
  Read it before you change a workflow, a build profile, or the release.
- **[docs/TESTING.md](./docs/TESTING.md)** — how to write a test that fails
  only when the behavior breaks. Read it before you add, change, or review a
  test, or before a browser check of the ADE page.
- **[docs/DESIGN-SYSTEM.md](./docs/DESIGN-SYSTEM.md)** — the ADE
  catalog: tokens, components and shortcuts. Read it before a visual change
  or a new key in the ADE, and build from a component it lists. A new
  component, color, spacing value or shortcut gets its entry there first.

## Architecture — ports & adapters, ubiquitous-language-first

Ralphy is **hexagonal (ports & adapters)** at the crate boundary. It uses DDD
only in the **tactical** sense: the [CONTEXT.md](./CONTEXT.md) glossary *is* the
ubiquitous language, and each crate is roughly one bounded context.

- **`ralphy-core` is the center and depends on no vendor.** It defines the agent
  contract (the *port*) and owns the queue lifecycle, git/forge, and run
  reporting. It must never depend on a `ralphy-agent-*` crate or on
  `ralphy-adapter-support`. Dependencies point *inward*, toward core
  ([ADR-0002](./docs/adr/0002-core-agnostic-adapter-boundary.md)). If core seems
  to need something vendor-specific, the design is wrong: put it behind the
  contract instead.
- **Each `ralphy-agent-*` crate is an adapter** that implements that port. There
  is one crate per vendor, and it holds everything that is vendor-specific
  (execution mode, completion protocol). **`ralphy-adapter-support`** is the
  vendor-*neutral* code that the adapters share. Its one `Outcome` comes from
  the shared classifier ([ADR-0023](./docs/adr/0023-shared-outcome-classifier.md)).
- **`ralphy-cli` is the composition root** — the one place that connects every
  vendor. A list of vendors lives only there and in the places the
  [ADR-0040](./docs/adr/0040-agent-adapter-onboarding-contract.md) inventory
  names (for example the daemon roster and the usage scan) — never in a doc,
  including this file. A new place that needs the list is added to that
  inventory first. Adding a vendor means changing every place in that
  inventory, across its five tiers, not only adding a crate.

## Hard rules (an agent will get these wrong without being told)

- **Run CI's gate before you call a change done.** The source of the gate is
  [.github/workflows/ci.yml](./.github/workflows/ci.yml) and the test jobs of
  [release.yml](./.github/workflows/release.yml); an ADR or doc that lists
  other commands is out of date. A pull request runs every lint step and the
  test suite on Linux, and clippy on Windows too; the Windows and macOS
  suites run only before a release
  ([ADR-0095](./docs/adr/0095-a-pull-request-runs-the-linux-suite.md)). So
  the local run is the only Windows test before a merge. The local gate is
  one command:

  ```sh
  cargo run -q -p xtask -- gate
  ```

  It runs the local form of every CI check, in the order of
  `crates/xtask/src/gate/steps.rs`, to the end, and prints one row per step.
  The gate passes when every row is `ok` and the exit code is 0. `MISSING`
  (a tool that is not on `PATH`) fails it, as `FAILED` does. The one
  optional tool is `cargo-zigbuild`: without it, the `clippy-linux` row says
  `skipped (no tool)` (docs/BUILDING.md → *Linux clippy from Windows*). The
  output of
  a step is in `target/gate/<step>.log`; its first line is the command that
  runs the step alone. `--fast` skips the workspace tests and the doctests,
  for the loop while you work, but runs the daemon's pins on its own source
  (`source-pins`). While you work, rerun only a step that failed, with the
  command on the first line of its log. Before a pull request that changes
  Rust code, run `gate --fast` once and, on Windows, the suite:
  `cargo nextest run --workspace --locked` and
  `cargo test --doc --workspace --locked`. The full gate is not required;
  run it when you have no pull request to check the lint. When every file the
  branch changes since `main` (commits, working tree, new files) is Markdown
  outside `assets/` and `crates/`, the gate skips the code steps listed in
  `crates/xtask/src/gate/scope.rs`: their rows say `skipped (docs)`, and
  that is a pass. `--all` runs them anyway. A new
  check in CI gets its step in `steps.rs`: the ratchet
  `the_gate_mirrors_every_ci_step` fails until it has one. When the `oxfmt`
  step fails, its command without `--check` writes the format.

  The tools: cargo-nextest (`cargo install cargo-nextest --locked`), Node
  22.18 or later, and the three binaries pinned in the `env` of `ci.yml`
  (`ACTIONLINT_*`, `MACHETE_*`, `TYPOS_*`):
  `cargo install --locked --version <v> cargo-machete`,
  `cargo install --locked --version <v> typos-cli`, and
  `go install github.com/rhysd/actionlint/cmd/actionlint@v<v>` (or the
  release binary from `https://github.com/rhysd/actionlint/releases`).
  Three more tools run in the gate. `shellcheck` is pinned by `SHELLCHECK_*`
  in `ci.yml`: the release binary from
  `https://github.com/koalaman/shellcheck/releases`, or
  `./.github/scripts/fetch-shellcheck.sh` on Linux. With `shellcheck` on your
  `PATH`, actionlint checks the shell in each `run:` step too, as CI does.
  PSScriptAnalyzer is pinned by `PSSCRIPTANALYZER_VERSION`: in PowerShell 7
  (`pwsh`), `Install-Module PSScriptAnalyzer -RequiredVersion <v> -Scope
  CurrentUser`. `gitleaks` is pinned by `GITLEAKS_VERSION` in
  `security.yml`, where CI runs it:
  `go install github.com/gitleaks/gitleaks/v8@v<v>` (or the release binary
  from `https://github.com/gitleaks/gitleaks/releases`). Markdown is checked
  with `npx`, so it needs no install. Why nextest, and why the suite is slow
  on Windows: [docs/BUILDING.md](./docs/BUILDING.md). Every `cargo` command in a
  workflow has `--locked`: the ratchet
  `every_cargo_command_in_a_workflow_is_locked` fails when one does not.

  New ADE code is a `.ts` module, never a new `.js` file
  ([ADR-0075](./docs/adr/0075-the-workbench-script-is-written-in-typescript.md)).
  Import a type with `import type`: the build removes types without
  knowing which imports are types.
  The ADE markup holds bindings only: no HTML comment, and an Alpine
  attribute is one member read or one call
  ([ADR-0073](./docs/adr/0073-the-workbench-script-is-cut-into-alpine-components.md)).
  A new `*.test.mjs` file runs only when `ui-tests/index.mjs` imports it.
  Before a change there, read
  [docs/WORKBENCH-BUILD-GUIDE.md](./docs/WORKBENCH-BUILD-GUIDE.md): vendored
  libraries, touch rules, the clipboard contract.

  **On a pull request, CI also fails on a new duplicated block:** the
  `jscpd` step, with the settings in `.jscpd.json`.
  A clone is new when the base branch does not have it, and an edit inside
  an old clone makes it new too. When the two copies are one rule, merge
  them. When they are two rules, put the copy between
  `// jscpd:ignore-start` and `// jscpd:ignore-end`, with a comment that
  says why they change for different reasons.
- **A change to the shipped surface needs a changelog fragment:** one file per
  PR, `changelog.d/<pr-or-issue-number>.md`, or a short name for the work when
  there is no number: one short sentence that names the *capability*, not
  the diff. A refactor, and a fix to a feature that no release has shipped
  yet, take `kind: internal`. CI fails a PR that
  touches the shipped surface (`crates/*/src/`, the UI assets, `assets/`)
  without one. Kinds, length limits, `headline:` and `topic:` are in
  [changelog.d/README.md](./changelog.d/README.md). Check with
  `cargo run -q -p xtask -- changelog --check`. `CHANGELOG.md` and
  `changelog.json` belong to the `changelog` xtask: edit only fragments.
- **Cross-platform, always.** Ralphy ships on **Windows, Linux and macOS**.
  The tests of all three run in the release workflow, before the packages
  are built; a pull request runs the Linux suite only. A change to Windows code
  (`#[cfg(windows)]`, a path, a spawn) runs the suite on Windows before it is
  called done. A change to Linux or macOS code (`cfg(target_os = …)`,
  launchd, file watching, a PTY) is checked before the tag by a manual run
  of the release workflow (`gh workflow run release.yml --ref <branch>`). Build paths with `std::path`, spawn a program directly with its
  arguments, and take temporary directories from `tempfile`. Subprocess and
  PTY behavior is tested against a Rust helper binary, never a shell script
  (docs/TESTING.md → *What may be faked*). Measured platform differences are
  in [docs/TESTING-TRAPS.md](./docs/TESTING-TRAPS.md).
- **A change to a command updates its help, its examples and `llms.txt` in
  the same pull request.** `llms.txt` is the guide that `ralphy guide`
  prints; the examples of each `--help` are in
  `crates/ralphy-cli/src/cli/examples/`. An example is one line with the
  task the reader wants, then one command line; where PowerShell and a
  POSIX shell differ, show both. The tests find a removed flag, a missing
  command or a broken link, not a sentence that is no longer true: before
  each tag, the release reads the whole `llms.txt` and corrects it
  ([docs/BUILDING.md](./docs/BUILDING.md) → *To cut a release*).
- **The public crate API is stable by default.** Moving code inside a crate must
  not change the `pub` surface or its import paths; re-export from the parent
  module. A change to the public API is a design decision, not a side effect.
- **File size is measured by tools, not by you.** Write the code, then run
  the gate; do not plan a change around a size. A source file has at most
  500 lines, every line counted: code, comments, blank lines and tests, in
  Rust, TypeScript, HTML and the `.mjs` test files. A line of Rust or
  TypeScript has at most 100 characters, comments and strings included;
  HTML and `.mjs` lines are not measured.
  Wrap the comment, continue the string with `\` or `concat!` (in
  TypeScript, join `"…" +` pieces), or move the test data to
  `tests/fixtures/`. The gate fails every file over a limit, old or new.
  The local form:

  ```sh
  cargo run -q -p xtask -- oversized --check
  ```

  When a size check fails, the split is part of your task: split along a
  responsibility the file already has, in its own commit that changes no
  behavior, by [ADR-0022](./docs/adr/0022-file-split-conventions.md). An
  ADE module is cut by
  [ADR-0073](./docs/adr/0073-the-workbench-script-is-cut-into-alpine-components.md).
- **Function complexity is measured by tools too.** A production function
  may score 10: cognitive complexity in Rust, oxlint's `complexity` in
  TypeScript. A closure and every `#[cfg]` branch count toward the function
  around them. Test code is not measured. A function over 10 fails, with
  no list of old ones: the xtask checks Rust, and the oxlint command above
  checks TypeScript. The local form for Rust:

  ```sh
  cargo run -q -p xtask -- complexity --check --base main
  ```

  It also lists the Rust functions at 7 to 10 in the files you changed:
  give a new branch in one of them its own function. When the check fails,
  split the function as a file is split above. An exception is a line
  right above the function, with a reason: `// complexity-exception:
  <reason>` in Rust, `// oxlint-disable-next-line complexity -- <reason>`
  in TypeScript. The ratchet `complexity_exceptions_do_not_grow` counts
  them, and the count may only go down
  ([ADR-0081](./docs/adr/0081-function-complexity-is-a-gate.md)).
- **Comments are expensive; clear code is cheap.** Every comment line is read
  by each agent that opens the file and counts toward the file's size limit.
  Make the code explain itself first: a precise name, a small function, a
  type. Then comment only what the code cannot show: an invariant, a measured
  fact (with the tool and version), a limit, or the ADR/issue that decided it.
  One line where one line is enough; a doc comment says what the item is for
  in one sentence. A comment is written for the next agent that edits the
  code: it does not retell what the code does, the previous diff, the bug
  report, or a rejected alternative. When code moves, its comment moves with
  it or is deleted.
- **Text a user reads never cites an ADR.** An ADR number or a `docs/adr` path
  means something only to a developer of Ralphy. This covers UI text, `--help`
  (clap prints the `///` doc comments of the CLI structs), log lines, error
  messages, comments posted to GitHub, and files Ralphy generates. Cite the
  ADR in a `//` comment next to the code instead. CI checks Rust string
  literals, `--help` text, and UI text for this.
- **Tests live next to the code they test, inside `#[cfg(test)]`,** not in a
  parallel source tree. Unit tests stay in the same crate: an inline
  `#[cfg(test)] mod tests`, or, after a split, a sibling file such as
  `foo/tests.rs`. Integration tests (public API only) go in the crate's
  `tests/`, with data in `tests/fixtures/`. A **test helper child binary** goes
  in `src/bin/<name>_test_child.rs`, because `CARGO_BIN_EXE_*` is only visible
  to integration tests (docs/TESTING.md → *What may be faked*).
- **Every new test is seen red, alone.** Before you commit it, apply one
  mutation to the production code, watch the test fail, revert, and write the
  mutation in the commit body as `red: <file> <mutation> fails <test>`. If
  another test already fails under that mutation, extend that test, or pick a
  mutation only the new test catches. The rules are in
  [docs/TESTING.md](./docs/TESTING.md).
- **Make the smallest change that fits the existing crate boundaries.** A new
  trait, generic, crate, or layer of indirection needs a real second caller or
  an ADR that decides it — never "for flexibility" (`anti-over-abstraction`).
  A closed set of variants is a Rust `enum` or a TypeScript union of string
  literals, matched exhaustively (`match`; `switch` with a `never` default),
  so the compiler lists every place a new variant must change. A trait or an
  interface is for an open set, such as the agent adapters. TypeScript `enum`
  does not build here (`erasableSyntaxOnly`).
- **Duplication: merge one rule, keep two rules apart.** DRY is about
  knowledge, not text. Before two pieces of code become one helper, ask if
  they change for the *same reason*. An age limit and a stock quantity can
  both be "an integer ≥ 0" today, but they are two rules: they stay two
  functions. One rule written in two places (a limit, a format, a path rule)
  becomes one function or constant, even inside one crate.
- **Your task sets the scope of your fixes.** The task is what you were asked
  to do, plus any extra work the person asking names. Fix a code defect inside
  the code your change edits; the baselines below apply there. For a
  code defect you see elsewhere, write in your final report its `file:line`,
  what is wrong, and the rule it breaks; a human decides whether it becomes an
  issue. A ratchet (docs/ARCHITECTURE.md §8) is part of your task whenever
  your change moves its count.
- **English is the written language of the repo.** ADRs, docs, GitHub issues
  and PRs, commit messages, and code comments are in English, whatever language
  the conversation is in. Issues matter most: an agent executes them, and they
  quote English ADRs, identifiers, and paths, so an issue in another language
  mixes two languages in every sentence.
- **Plain English, literal sentences.** Everything written in this repo is read
  by people for whom English is a second language: UI text, changelog, docs,
  ADRs, issues, commits, and comments. Use common words and short, direct,
  literal sentences. Idioms and figures of speech (*reads at a glance*, *for
  free*, *out from under*) are the thing to replace. Technical terms from
  [CONTEXT.md](./CONTEXT.md) are fine; slang is not. UI text goes further: no
  tool jargon either (*scrollback* → "the text in this console"), by
  [ADR-0065](./docs/adr/0065-the-workbench-written-voice.md) §10.
- **To run your change in the local daemon, use the update script.**
  `scripts/update-ralphy.ps1 -Yes` builds the checkout, replaces the
  installed binary, and restarts the daemon and its WSL peer. Details:
  [docs/BUILDING.md](./docs/BUILDING.md) → *Updating the local daemon from
  source*. The restart closes every console of the daemon. If your own
  process descends from the daemon (follow the parent PIDs up to the `pid=`
  in `~/.ralphy/daemon.pid`), the restart ends you too: run it only when the
  person asks you to in the current conversation, and before you run it,
  say that your session will end. The update runs in a process that is not
  your child, so it finishes without you, and the person reads its result
  with `-Status`. With no such request, ask the person to run it. Read the
  result from the exit code (0 OK, 1 failed and the previous version runs,
  2 no daemon runs, 4 cancelled) or `-Status`. Never
  stop a `ralphy` process by its name: the person's own daemon runs on the
  same machine.
- **Commit on the current branch.** Create a branch, push, or open a PR only
  when someone asks you to. A human reviews and merges.

## Lint gate

The lint rules, their debt and the plan that turns the rest on are in
[docs/lint/lint-transition.md](./docs/lint/lint-transition.md).

- Before you call a change done, run the gate (Hard rules above). While you
  edit, run `cargo run -q -p xtask -- gate --fast` and fix what it reports
  before you go on.
- When a rule fails, fix the cause:
  - an error, a `Result` or a Promise that nobody reads goes to its caller or
    to the log;
  - `any`, a cast, `!` or `unwrap` becomes a value narrowed once, where it
    enters: `apiFetch` and `socketFrame` in `wb-api.ts` for the ADE;
  - `exit` becomes a return from `main`; the environment is not written while
    threads run;
  - a print: output goes through `crates/ralphy-cli/src/output.rs`
    (`out!`, `outln!`, `eoutln!`); a binary crate's root carries the one
    expect;
  - a function that is too complex is a god function, and a file that is too
    long a god file: split each by the responsibilities it already carries,
    or rewrite the function with guard clauses or a table of cases;
  - a duplicated block that is one rule becomes one function named for the
    rule; two rules that only look alike stay two, with the ignore marker and
    its reason.
- In the ADE, HTML and logs go through `wb-html.ts` and `wb-log.ts`:
  `setMarkup`, `setSanitizedHtml` or `setSanitizedSvg` writes `innerHTML`,
  and `devLog` and its siblings write the browser console.
- An exception is the last resort, with a reason that says why the rule is
  wrong at that line: `#[expect(<lint>, reason = "...")]` in Rust,
  `// oxlint-disable-next-line <rule> -- <reason>` in TypeScript,
  `// ast-grep-ignore: <rule-id> -- <reason>` for an ast-grep rule.
- Linter configs, debt lists, drafts and ratchet constants change only when
  the task is about them, and a count only goes down.
- The lines you add meet every rule of the target, the rules still on a debt
  list too: the gate fails on a debt rule's site on a new line.

## Rust baseline (applies to every Rust change)

The full `/rust-skills` set (179 rules) is for reviewing non-trivial code or a
specific concern; invoke it when you need it. The rules below apply to every
change without invoking anything. Each one names its rule, so
`/rust-skills <name>` shows the bad and good examples. Clippy in the gate
already denies a `std::sync` lock guard held across an `.await`.

- **Errors — Ralphy drives subprocesses, so most code paths can fail.** No
  `.unwrap()`/`.expect()` on anything recoverable (spawn, I/O, git, network,
  parse). `expect()` is allowed *only* for a broken invariant that would be a
  bug, and its message says why the invariant holds (`anti-unwrap-abuse`,
  `anti-panic-expected`, `err-expect-bugs-only`). Never ignore an error — no
  `let _ = result`, no bare `.ok()`, no empty `if let Err(_)`: handle it or
  return it (`anti-empty-catch`). Return errors with `?` and add
  `.context()`/`.with_context()` at each boundary, so the chain reads
  "what failed: why" (`err-context-chain`). Error messages start lowercase and
  have no final punctuation, because they are chained (`err-lowercase-msg`).
  Use `anyhow` in the application and composition code, and a `thiserror` type
  where callers must match on the error (`err-anyhow-app`, `err-custom-type`).
- **Signatures.** A fixed set of values or a domain identity is an `enum` or
  newtype, not a `String` — this is how the CONTEXT.md vocabulary shows up in
  the types (`anti-stringly-typed`).

## TypeScript baseline (applies to every ADE change)

- **Errors.** A `catch` handles the error or throws it again. An empty
  `catch {}` is only for a failure that nothing reads, such as closing a
  socket that is already gone, and a comment on it says so. The lint allows
  every empty `catch`, so this rule is not checked.
- **No explicit `any`, with no exception.** Every module has zero: oxlint
  refuses one (`typescript/no-explicit-any` in `.oxlintrc.json`, no
  override), and so does `explicit_any_matches_the_baseline` in
  `crates/xtask/tests/ratchets/` (`ANY_BASELINE` is empty). Give the value
  its real type. A JSON reply of the daemon is read through `apiFetch`
  (`wb-api.ts`), which types it by route, and a socket frame through
  `socketFrame` in the same module. `unknown` is only for other data from
  outside (`postMessage`, `localStorage`, an uploaded file), narrowed
  right after. No `as unknown as`
  and no `@ts-ignore`, `@ts-expect-error` or `@ts-nocheck`
  (`no_escape_hatch_in_the_workbench`).

## Tools

- Before reading a whole source file, to find code by its shape (a call with a
  given argument, an empty block, an implementation), or to rewrite one shape
  at many sites, use ast-grep: [docs/ast-grep.md](./docs/ast-grep.md).

## Where things live

- `assets/prompts` — the plan and execute charters. They run in **every
  project** Ralphy works on, so a rule only for Ralphy's own code goes in this
  file, not there. Plan prompts are generated from `assets/prompts/plan/` (see
  its README).
