# Building Ralphy

Ralphy ships as a single self-contained executable — `ralphy.exe` on Windows, `ralphy`
on Linux and macOS. To build it yourself you need the
[Rust toolchain](https://www.rust-lang.org/tools/install).

```bash
git clone https://github.com/paulocorcino/ralphy
cd ralphy
cargo build --release
# binary at target/release/ralphy  (target\release\ralphy.exe on Windows)
```

Run `target/release/ralphy install` to put it on your `PATH`, so you can run `ralphy`
from any repo: it links the build into a folder in your home and adds that folder to
your `PATH` (see the README). The
bundled skills (`reviewer`, `setup-pocock`, `staged-plan`) are embedded into the binary at build time —
there's nothing else to install or copy alongside it.

## Prerequisites

`ralphy init` enforces this environment before it runs; the same set is what any
repo needs at runtime:

- **git** — ralphy shells to the `git` CLI (no libgit2) to branch, commit, tag
  the pre-run marker, and undo. On Windows install
  [Git for Windows](https://git-scm.com/download/win), which also provides
  **git-bash**: on Windows, ralphy sets the Cursor agent's `SHELL` to it. On
  Linux/macOS use your package manager.
- **python** — backs the `reviewer` skill's `scripts/*.py` (`python` or
  `python3` on `PATH`).
- **gh** — the [GitHub CLI](https://cli.github.com/), **authenticated**
  (`gh auth login`); ralphy uses it for every forge operation.
- **a GitHub remote** — the repo's `origin` must point at GitHub.
- **an agent CLI** — at least one supported vendor CLI installed and logged in.
  `ralphy run --help` lists the supported agents under `--agent`.

To run the test suite:

```bash
cargo nextest run --workspace   # the gate CI runs
cargo test --workspace          # same tests, ~50% slower
```

[cargo-nextest](https://nexte.st/) (`cargo install cargo-nextest --locked`) is
what CI runs and what you want locally. `cargo test` executes one test binary at
a time; this workspace has ~50 of them, so the cores sit idle while the long
ones — the queue-lifecycle tests, which shell out to `git` for every scenario —
run alone. Nextest schedules every test across a single pool. Measured on a
12-core Windows box: **190s → ~130s**.

Nextest does not run doctests, so CI keeps a separate `cargo test --doc` step.

Two notes for a slow suite, both measured on Windows:

- The suite is bound by **process creation**, not by Rust. A bare `git --version`
  spawn costs ~68ms here against ~15-25ms on a box whose antivirus is not
  inspecting the build tree. Excluding the repo's `target/`, `~/.cargo`, and the
  `rustc`/`cargo`/`git`/`link` executables from real-time scanning gives the
  largest gain. The operator decides whether to do it.
- Dependencies build optimized in dev (`[profile.dev.package."*"]` in the root
  `Cargo.toml`) because the daemon's PBKDF2 tests are otherwise the slowest in
  the workspace. That override does not touch CI, which tests with the `ci`
  profile: `release` optimization without the `release` link settings.

## CI & releases

Six GitHub Actions workflows live under [`.github/workflows/`](../.github/workflows/):

- **`ci.yml`** — runs on every push to `main` and every PR. With the test
  jobs of `release.yml` it is the source of the gate; `cargo run -p xtask --
  gate` runs the same checks in their local form. A `test` job builds the
  workspace with the `ci` profile and runs the suite (`cargo nextest run`)
  and the doctests on Linux only, about 9 minutes
  ([ADR-0095](./adr/0095-a-pull-request-runs-the-linux-suite.md)). macOS and
  Windows run the suite in `release.yml` (below); the author runs the
  Windows suite locally before a pull request. A `lint` job checks
  formatting (`cargo fmt --check`), lints (`cargo clippy --all-targets -D
  warnings`), the workbench text (`xtask ui-copy --check`) and runs the
  ratchets in `crates/xtask/tests` (`cargo test -p xtask`), once on Linux.
  A `clippy-windows` job runs the same clippy command on Windows, because
  clippy does not read the `cfg(windows)` code on Linux.
  A `ui-tests` job runs `node --test crates/ralphy-daemon/ui-tests` and oxlint
  once on Linux. A separate job, `changelog`, runs **on pull
  requests only**: it fails when the diff touches the shipped surface
  (`crates/*/src/`, the ADE UI assets, `assets/`) without a `changelog.d/` fragment, and it checks
  that the fragments present parse. A human overrides it with the `no-changelog`
  label. The job `oversized` runs
  `cargo run -p xtask -- oversized --check` on every push. It fails any
  source file over 500 lines (every line counted, in Rust, TypeScript,
  HTML and `.mjs`) or any Rust or TypeScript line over 100 characters (ADR-0022 §9).
  The job
  `duplication`, on pull requests only, runs jscpd (a release binary pinned
  by version and checksum) with the settings in `.jscpd.json`. It fails when
  the pull request adds a clone that the base branch does not have. An edit
  inside a clone that already exists also makes it new, because jscpd
  fingerprints the text of the clone. The job `complexity`, on every push
  and pull request, runs `cargo run -p xtask -- complexity --check`. It
  fails when a Rust production function scores over 10 and has no
  `// complexity-exception: <reason>` line above it (ADR-0081). The
  TypeScript limit is oxlint's `complexity` rule in `.oxlintrc.json`, which
  the `ui-tests` job runs. The oxlint version and checksum are in the
  workflow `env`, read by `.github/scripts/fetch-oxlint.sh`. The same job
  runs oxlint a second time with `--type-aware`, over the modules
  `crates/ralphy-daemon/assets/ui/*.ts` by name: those rules read the types
  through tsgolint. `TSGOLINT_VERSION` and `TSGOLINT_SHA256` in the workflow
  `env` pin it; `.github/scripts/fetch-tsgolint.sh` downloads the npm
  tarball of `@oxlint-tsgolint/linux-x64`, checks it, and oxlint finds the
  binary through `OXLINT_TSGOLINT_PATH`. The job then runs `oxfmt --check`
  over the same modules, with the settings in `.oxfmtrc.json` (width 100,
  LF line ends). `OXFMT_VERSION` and `OXFMT_SHA256` in the workflow `env`
  pin it, and `.github/scripts/fetch-oxfmt.sh` downloads the release
  binary and checks it. A new oxfmt version can format some text in
  another way, so each version raise comes with its own reformat commit,
  which changes only the formatted files. The job `checks`, on every push
  and pull
  request, runs four checks on Linux that no test makes: `actionlint` over
  the workflows (with the runner's `shellcheck` over their shell), `cargo
  machete` for a dependency that no source names, `typos` for spelling
  (the words it accepts are in `_typos.toml`), and `cargo doc --workspace
  --no-deps` with `RUSTDOCFLAGS="-D warnings"`. The three tools are release
  binaries pinned by version and checksum in the workflow `env`
  (`ACTIONLINT_*`, `MACHETE_*`, `TYPOS_*`), fetched by
  `.github/scripts/fetch-actionlint.sh`, `fetch-cargo-machete.sh` and
  `fetch-typos.sh`. To move a pin, change the version and the checksum of
  the release asset together. Every `cargo` command in every workflow has
  `--locked`, so CI builds the lock file as it is; the ratchet
  `every_cargo_command_in_a_workflow_is_locked` (in `crates/xtask/tests/`)
  fails when one does not.
- **`release.yml`** — builds the shippable artifacts for every platform:
  - `ralphy-<version>-windows-x64.zip`
  - `ralphy-<version>-linux-x64.tar.gz` — a **static musl** binary with no glibc
    dependency, so it runs on any Linux distro (tar preserves the executable bit)
  - `ralphy-<version>-linux-arm64.tar.gz` — the same static musl build for
    64-bit ARM, built on GitHub's ARM runner (`ubuntu-24.04-arm`)
  - `ralphy-<version>-macos-x64.tar.gz` — Intel, floored at macOS 12 Monterey
  - `ralphy-<version>-macos-arm64.tar.gz` — Apple Silicon, floored at macOS 12 Monterey

  Each contains the binary (`ralphy.exe` / `ralphy`) plus `README.md`, `LICENSE`,
  and this `BUILDING.md`. Because the prompts and skills are embedded in the binary
  on every platform, those archives are everything a user needs.

  Before any package is built, six jobs must pass. `linux-test` builds and
  runs the suite (via `cargo nextest run`, plus a `cargo test --doc` step for
  the doctests nextest skips) with the `ci` profile and `--no-fail-fast`.
  `linux-install` checks `install.sh` with
  `.github/scripts/check-install-sh.sh` against a fake release served on
  loopback. `windows-test`
  builds and runs the suite with the `ci` profile, through
  `.github/scripts/nextest-windows.ps1`, which bounds the run at 14 minutes
  and kills what a hung test left alive (#441), and runs the doctests.
  `windows-install` checks `install.ps1` against a fake release served on
  loopback. `macos-test` runs the suite and the doctests, and registers,
  probes and removes the launchd autostart agent: the one place `launchctl`
  runs for real. `macos-install` runs the same `install.sh` check as
  `linux-install`. A failure stops the
  release; fix it on `main` and tag again. To check a branch before a tag,
  run the workflow by hand: `gh workflow run release.yml --ref <branch>`
  builds the packages as artifacts and publishes nothing.

  The build step of each package reads `RALPHY_GDRIVE_CLIENT_ID` and
  `RALPHY_GDRIVE_CLIENT_SECRET` from the repository secrets of the same names,
  and embeds them as the Google Drive client. A build without the two
  variables, such as a local `cargo build` or the test suite, has no Google
  Drive: Settings says that this build cannot connect a cloud storage.

  A tag with a hyphen (`v0.1.0-rc.20`) is published as a GitHub pre-release.
  The release builds without a cargo cache, so a cache written by another run
  cannot reach a published binary. The publish job signs a build provenance for
  each archive. Check it with
  `gh attestation verify <archive> --repo paulocorcino/ralphy`.

- **`security.yml`** — runs on every push to `main`, every PR, and once a day,
  because a new advisory can make an unchanged tree unsafe. `cargo deny check`
  applies [`deny.toml`](../deny.toml): RustSec advisories, licenses,
  crates.io as the only source, and one version per crate. The duplicates of
  today are in its `skip` list, each with the upstream release that removes
  it; a new duplicate fails, and so does an entry whose duplicate is gone.
  gitleaks looks for committed secrets
  ([`.gitleaks.toml`](../.gitleaks.toml); a reviewed false positive goes in
  `.gitleaksignore`). zizmor checks the workflows themselves. On a PR, the
  dependency review fails when a new dependency has a known vulnerability. Run
  `cargo deny --locked check -D unmatched-skip -D unmatched-skip-root
  -D unnecessary-skip` before you add or update a crate: CI passes
  `--locked`, and without it a stale `Cargo.lock` passes locally.
- **`codeql.yml`** — CodeQL static analysis of the Rust code, the ADE
  JavaScript and the workflows, on every push to `main` and once a week. A PR
  is analyzed for JavaScript and the workflows only: the Rust analysis took
  12 minutes, the longest job of a PR. On `main` a new merge does not cancel
  the analysis of the one before, so each merge gets a Rust analysis. The
  results are in the repository's Security tab and in review comments on the
  PR. Test files (`tests/`, `tests.rs`, `*_tests.rs`) are not analyzed: they
  hold fixed keys on purpose and never ship. A test module inside a source
  file is analyzed; dismiss a false alert there with its reason.
- **`capabilities.yml`** — on every PR, lists what the change adds that gives
  the code a new power: network access or a URL host the repository did not
  name before, a subprocess, `unsafe`, a read of a secret, encoded or minified
  text, dynamic JavaScript code, a new crate, a build script, a changed
  workflow, or changed agent instructions. Each finding is an annotation on the
  diff. The detector runs from the base branch's code, so a PR cannot change
  the rules that check it. A PR from outside the maintainers fails while it has
  findings; a maintainer reads the lines and adds the `capability-reviewed`
  label. The label approves only the commits present when it was added: after
  a new push, remove the label and add it again. For a maintainer's own PR the
  findings are reported and do not fail the check. Run it locally with
  `cargo run -p xtask -- capabilities --base origin/main`.
- **`refresh-seed.yml`** — a scheduled (weekly) maintenance job that keeps the
  offline pricing floor current without hand-edits (ADR-0034 A3, issue #290). It
  runs the generator (below) and opens a **diffable PR only when the seed
  changes**, with the `no-changelog` label. A human reviews it as data before it
  merges. No build step fetches prices; the refresh runs only here. The PR
  starts no check, because the workflow token opened it: close and reopen it
  to run them. A run of the job that fails opens an issue with its link.

Every action is pinned to a commit SHA, with the version in a comment, and
[`dependabot.yml`](../.github/dependabot.yml) proposes the updates.
[`CODEOWNERS`](../.github/CODEOWNERS) names the owner of the workflows, the
`Cargo.toml` files, `build.rs`, the prompts, the plugin skills, and the vendored
UI code. It blocks a merge only when branch protection on `main` requires Code
Owner review, and `main` has no branch protection today.

### Linux clippy from Windows

Clippy checks only the code of the target it builds for. On Windows, the
`cfg(target_os = "linux")` and `cfg(unix)` code is not checked, so a lint
error there shows up first in the pull request. To check it before a push,
install `cargo-zigbuild`. Zig is then the C compiler for crates such as
`ring`, so no Linux GCC is needed:

```sh
winget install --id zig.zig --exact --scope user
cargo install --locked cargo-zigbuild
rustup target add x86_64-unknown-linux-gnu
```

The gate then runs the `clippy-linux` step. Its target folder is
`target/linux-clippy`. When `cargo-zigbuild` is not on `PATH`, the row says
`skipped (no tool)`, and the gate still passes. To run it alone:

```sh
cargo-zigbuild clippy --target x86_64-unknown-linux-gnu --target-dir target/linux-clippy --locked --workspace --all-targets --all-features -- -D warnings
```

Use `cargo-zigbuild clippy`, not `cargo zigbuild clippy`: the second form
is refused. Measured on 2026-12-20 (cargo-zigbuild 0.25.1, zig 0.17.1,
Rust 1.100.1): 4 min 0 s from an empty folder, 3 s with nothing changed.

WSL2 with a Rust toolchain also works: run `cargo clippy` in the
distribution on `/mnt/c/...`, with `CARGO_TARGET_DIR` in the Linux home. On
the same machine and day it took 4 min 8 s from an empty folder and 30 s
with nothing changed, because cargo reads the Windows files through the
`/mnt/c` mount. It also needs the Virtual Machine Platform, which some
machines have turned off.

macOS code cannot be checked from Windows in this way: building for a
macOS target needs Apple's SDK. It is checked by the macOS suite in
`release.yml`.

## Pricing seed refresh (`xtask`)

The offline price floor lives in `assets/pricing/`:

- **`models-dev-seed.json`** — machine-owned. Covers the providers Ralphy drives:
  **anthropic, openai, google, moonshotai** (matching the resolver's
  provider-prefix synthesis). Regenerate it with:

  ```bash
  cargo run -p xtask -- refresh-seed
  ```

  This fetches the live models.dev catalog. For each id already in the seed, it
  updates the price where upstream publishes one. It adds each new id of a
  driven provider that has a usable cost, except an id that ends in a date. It
  drops no id, so vendor spellings the catalog does not carry (Copilot's
  dotted ids, the CLI's Gemini forms, `kimi-for-coding`) survive. Output is sorted
  for a reviewable diff; a no-op run leaves the file byte-identical. The generator
  owns this file wholesale and never touches `slug-overlay.json`.
- **`slug-overlay.json`** — human-owned. The vendor-internal rates no catalog
  publishes. The refresh never touches it (ADR-0034 A3: one owner per file).

The seed follows the catalog: no price is held above it (ADR-0034 B4). Move
the `floor.rs` golden values with any accepted change of the refresh PR.

## Taking a release

`ralphy update` resolves the newest release on its channel (`rc` by default while
the project ships candidates, `--channel stable` otherwise), downloads the archive
for the host, **refuses it unless it matches the published `.sha256`**, and puts it
where the running binary is — rename-then-place, because Windows will not let a
running image be deleted but will let it be renamed. `ralphy update --check`
reports and changes nothing.

Replacing the file is not the end of it: a resident daemon keeps executing the
image it started with, so the update restarts it (`ralphy daemon restart`, which
reads the `daemon.pid` the daemon records at startup). A machine with no daemon
running gets none started.

The download path is exercised against what is actually published by an ignored
test that replaces nothing:

```bash
cargo nextest run -p ralphy-cli -E 'test(takes_a_published_release)' --run-ignored all
```

## Updating the local daemon from source (Windows)

`ralphy update` installs a published release. To run the code in your checkout
instead, use [`scripts/update-ralphy.ps1`](../scripts/update-ralphy.ps1)
(PowerShell 7.2 or later). It builds the folder as it is, uncommitted changes
included, and then replaces the installed binary and restarts the daemon. When
a WSL peer daemon runs (the systemd user unit `ralphy-daemon`, started from a
cargo build `…/release/ralphy`), it updates that one too.

```powershell
scripts/update-ralphy.ps1              # Windows, then the WSL peer
scripts/update-ralphy.ps1 -SkipWsl     # Windows only
scripts/update-ralphy.ps1 -Status      # the end of the last update's log
scripts/update-ralphy.ps1 -Rollback    # the binaries of the update before
scripts/update-ralphy.ps1 -ScrollProbe # with the scroll probe (Windows build)
scripts/update-ralphy.ps1 -GDriveClient <file> # with Google Drive (both builds)
Get-Help scripts/update-ralphy.ps1 -Full
```

`-ScrollProbe` builds the Windows daemon with the Cargo feature
`scroll-probe`: the page then records each console scroll to
`~/.ralphy/probe/scroll.jsonl`. No workflow turns this feature on, so a
release never has it
([ADR-0084](./adr/0084-the-scroll-probe-is-a-developer-build-only.md)). Its
tests run only with `cargo nextest run -p ralphy-daemon --features
scroll-probe`.

Google Drive needs an OAuth client in the binary, and a release gets it from
the repository secrets `RALPHY_GDRIVE_CLIENT_ID` and
`RALPHY_GDRIVE_CLIENT_SECRET`. A build from source has it only when the
client file is given: `-GDriveClient <file>`, or by default
`.ralphy/gdrive-client.json` in the checkout (gitignored). The file is the
one Google Cloud downloads for a "TVs and Limited Input devices" client. The
script passes the two values to both builds in their environment only.

How it runs:

- The work runs in a hidden process that Windows starts through WMI. That
  process is not a child of your terminal or of the daemon, so the update
  finishes even when the restart closes the console you started it from.
- Phases: build Windows, build the WSL peer, replace and restart Windows,
  restart the WSL peer. Nothing is replaced until both builds pass. A build
  that runs over 60 minutes is stopped with its whole process tree.
- At the end, when no Ralphy icon shows, it runs `ralphy tray install` and
  starts the tray with no window. It does not after `ralphy daemon install
  --no-tray`, with no desktop session, or as administrator. When the tray does
  not start, the update still succeeds and the log says so.
- After the builds, it waits 5 seconds (`-Delay`). Press C in the window to
  cancel; nothing is replaced.
- The restart closes every console of the daemon, and the agents inside stop.
  The script lists the open consoles and asks first. With no keyboard (an
  agent, a pipe) it stops unless you pass `-Yes`.
- It stops a process by its PID only: a `ralphy.exe` that holds the daemon
  port and is not the recorded daemon. Another program on the port stops the
  update. Other `ralphy` processes keep running and are listed in the log.
- The previous binary is kept as `ralphy.exe.prev` (WSL: `ralphy.prev`). When
  the new daemon does not answer on its port, the previous one is put back and
  started.
- The log is in `~/.ralphy/update-logs/`. Its last line is
  `RESULT: OK|FAILED|CANCELLED|DOWN`. Exit codes: 0 OK, 1 failed (the previous
  version runs), 2 no daemon runs, 3 the update ended with no result,
  4 cancelled.

Two facts the script depends on, both measured:

- The running binary is renamed to `ralphy.exe.old` (WSL: `ralphy.old`), never
  to another name. `ralphy daemon restart` recognizes the daemon by its
  program path, and it accepts only the `.old` and `.old.<digits>` names. With
  any other name it decides the pid was reused, clears `daemon.pid`, and does
  not stop the daemon. The new daemon then fails because the port is in use.
- On Linux, a build that writes over the running binary makes its
  `/proc/<pid>/exe` read `(deleted)`. Every verb that starts `ralphy` again
  then fails until a restart. The rename before the build keeps the old file.

## Changelog fragments (`xtask`)

Every pull request that changes what a user can see or do leaves one file behind:

```markdown
<!-- changelog.d/389.md -->
---
kind: feature
---
Paste a screenshot straight into a console.
```

`kind` is a closed set (`breaking`, `security`, `feature`, `fix`, `internal`) and
it is the only severity the release machinery has — it decides the heading, the
loudness of the ADE badge, and whether the release is announced at all
([ADR-0056](adr/0056-release-communication-and-the-update-watch.md)). The rules for
writing one are in [`changelog.d/README.md`](../changelog.d/README.md).

- **`changelog.d/*.md`** — human-owned. Written in the pull request, by whoever
  wrote the change. A CI job on pull requests fails when a change touches the
  shipped surface without one; a human applies the `no-changelog` label to
  override.
- **`CHANGELOG.md`** and **`changelog.json`** — machine-owned. Folded at release
  time, never hand-edited (ADR-0034 A3: one owner per file). `changelog.json` is
  the durable structured record; the markdown is rendered from it.

```bash
cargo run -p xtask -- changelog --check                 # do the fragments parse?
cargo run -p xtask -- changelog --pending               # what would the next release say?
cargo run -p xtask -- changelog --release v0.1.0-rc.20  # fold, and consume the fragments
```

The fold also writes `target/changelog/notes.md` (the release body) and
`target/changelog/announce` (`yes`/`no`) for you to read. The release workflow
does not use your copy: `target/` is not committed, so its publish job writes
both files again with `changelog --notes <tag>` from the committed
`changelog.json`.

Version numbers move together:

```bash
cargo run -p xtask -- bump 0.1.0-rc.20   # every crate manifest, in step
cargo check --workspace                  # moves Cargo.lock with them
```

Tag candidates as `v0.1.0-rc.N` — with the dot. The comparator normalizes both
spellings, but the dotted one is what orders correctly without help.

To cut a release: fold the fragments and bump the versions on a branch, test
it, merge it by a pull request, then tag the merge commit. `main` takes no
direct push: a ruleset requires a pull request and the checks of `ci.yml`.

```bash
git switch -c release/0.1.0-rc.20 origin/main
cargo run -p xtask -- changelog --release v0.1.0-rc.20
# review llms.txt now: see "Review the agent guide" below
cargo run -p xtask -- bump 0.1.0-rc.20
cargo check --workspace
git add -A                                   # NOT `commit -am`: see below
git commit -m "chore(release): 0.1.0-rc.20"
git push -u origin release/0.1.0-rc.20
gh pr create --fill
# after the merge:
git fetch origin
git tag v0.1.0-rc.20 "$(gh pr view release/0.1.0-rc.20 --json mergeCommit -q .mergeCommit.oid)"
git push origin v0.1.0-rc.20
```

**Review the agent guide before the commit.** After `changelog --release`,
read the whole `llms.txt`, the guide that `ralphy guide` prints. Compare it
with the new section of `CHANGELOG.md` and with the `--help` of each command
(`cargo run -q -p ralphy-cli -- <command> --help`). Correct a sentence that
is no longer true, and add an example for a new task an agent can now do.
The correction goes in the release commit. The release pull request says
that the review was done, and what it changed or that nothing changed. No
tag is made before this review.

**The first release with sealed secrets says what closes a store on Linux
and WSL.** On a host with no `systemd-creds --user` and no Windows
protection, the secrets are tied to the machine id, the UUID of the root
file system and the user. They do not open after `wsl --export` and
`wsl --import` give the distribution another machine id or file system, after
a restore of the files to a new disk, in a clone that gets a new machine id,
or for another user id. With `systemd-creds --user` (systemd 256 and later),
they do not open without the key of the host
(`/var/lib/systemd/credential.secret`), with another machine id, or for a user
with another name or id; and, where the credential uses a TPM, after the TPM is
cleared or the disk moves to another computer. A change of Secure Boot
does not close them, nor does a firmware update that keeps the TPM. The operator then signs in, pairs and adds the
hosts again. Write this in the release body, with the replacements that
[ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md)
D6 lists, and delete this paragraph.

**The same release says what closes a store on a Mac.** The secrets are tied to
the hardware UUID of the Mac and to the user id. They do not open on another
Mac, also after Migration Assistant, after a repair that gives the Mac another
board, or for another user id. An update of Ralphy does not close them, and,
by the source of the kernel, an update of macOS does not. A copy of the whole home folder, such as a backup, holds the UUID, so
say that a copy of `~/.ralphy` alone does not open elsewhere, and no more. Put
this next to the text on Linux, and delete this paragraph too.

**Check the store key of macOS by hand before a tag** that changes
`crates/ralphy-daemon/src/sealed/mechanism/`. The macOS suite makes and opens a
real binding in one process; it cannot update a binary. On a Mac, with a daemon
that has its own `RALPHY_DAEMON_DIR` and port:

1. Start the daemon, stop it, and run `ralphy doctor`: the secrets are tied to
   this computer. `head -1 "$RALPHY_DAEMON_DIR/store-key"` ends with `machine`.
2. Put another build of `ralphy` at the same path. `ralphy doctor` names no
   secret that is closed.
3. Run `ralphy doctor` with the same `RALPHY_DAEMON_DIR` over SSH and in a
   terminal of the desktop. Both give the same answer.

**Check the store key of WSL by hand before a tag** that changes
`crates/ralphy-daemon/src/sealed/mechanism/`. No suite runs a Windows program from
WSL. Use a Windows build and a Linux build of the same tree, a scratch folder on
each side, and a daemon port that is free. The first step writes the path file,
so it must not be the operator's daemon:

1. On Windows, start `ralphy.exe daemon --port 0` with `RALPHY_DAEMON_DIR` set to
   the Windows scratch folder, and stop it. The file `peers\windows-binary` there
   holds the path of that `ralphy.exe`.
2. In WSL, start `ralphy daemon --port 0 --peer-store <the Windows scratch folder
   below /mnt>` with its own `RALPHY_DAEMON_DIR`, in the home folder and not in
   `/tmp`, and stop it. `head -1 "$RALPHY_DAEMON_DIR/store-key"` ends with
   `windows-account`.
3. Run `ralphy doctor` in WSL with the same `RALPHY_DAEMON_DIR`: the secrets are
   protected by the system, and no secret is closed.
4. Run the same `ralphy doctor` in a service of the user manager, and then over
   SSH into the distribution. Both give the answer of step 3. For the service:
   `systemd-run --user --pipe --wait --setenv=RALPHY_DAEMON_DIR="$RALPHY_DAEMON_DIR" <the path of ralphy> doctor`.
5. Rename the file `ralphy.exe` and run `ralphy doctor` again. It says that Ralphy
   on Windows did not start, to start the Windows daemon or to update Ralphy, and
   to check that WSL can start Windows programs.

**Tag the merge commit of the release pull request, not the tip of `main`.**
A pull request merged after it brings code whose fragment the fold did not
read, so its change would ship without a line in the release notes.

**Do not run the release workflow by hand on the release branch.** The run
of the tag tests Linux, macOS and Windows before it builds, and it publishes
nothing when a test fails. A hand run before the merge tests the same tree a
second time. When the run of the tag fails, fix the cause, delete the tag,
and cut the release again.

**`git add -A`, not `git commit -am`.** `-a` stages modifications and deletions of
*tracked* files only. The fold deletes the fragments (tracked, so staged) and
writes `CHANGELOG.md` and `changelog.json` — which are untracked the first time,
and therefore excluded. Committing that way pushes a tag whose fragments are gone
and whose record was never committed, and the release then publishes the
"no changelog entry was recorded" body.

The build matrix produces every archive (each with a `.sha256` checksum) and a
final job publishes one GitHub Release with them attached. Its body is
`--notes-file`, rendered from the committed `changelog.json` by the same xtask —
not `--generate-notes`, which folds commit subjects that name the change rather
than the capability. `changelog.json` is attached as an asset so the ADE
can read it. A release carrying a `feature`, `breaking` or `security` fragment also
opens a Discussions announcement in the `Announcements` category; a fix-only
release does not. When the announcement fails, the release is still published,
without it.

You can also run the **Release** workflow manually (`workflow_dispatch`) to produce
the archives as downloadable run artifacts without publishing a Release.

## Layout

The map of the crates, with the component each one holds, is §4 of
[ARCHITECTURE.md](./ARCHITECTURE.md). The other paths:

| Path | Role |
| ------ | ------ |
| `crates/xtask/` | Out-of-band repo tooling (`refresh-seed`, `changelog`, `bump`, `ui-copy`, `asset-pins`, `capabilities`); not part of the shipped binary. |
| `scripts/` | Developer scripts that are not part of CI, such as `update-ralphy.ps1`. |
| `changelog.d/` | Human-owned changelog fragments, one per pull request; consumed by the `changelog` xtask. |
| `assets/pricing/` | The offline price floor: machine-owned `models-dev-seed.json` + human-owned `slug-overlay.json`. |
| `assets/prompts/` | The plan/execute prompt charters. |
| `assets/plugin/` | The Claude Code plugin (the `reviewer`, `setup-pocock` and `staged-plan` skills), embedded into the binary. |
| `docs/adr/` | Architecture decision records. |
