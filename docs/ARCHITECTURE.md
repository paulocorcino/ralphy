# Architecture

This is the map of Ralphy's architecture. It points to the decisions in
[docs/adr/](./adr/) and to the words in [CONTEXT.md](../CONTEXT.md); it does
not repeat them. When this file and an ADR disagree, the ADR is correct: fix
this file.

## 1. How to use this file

Read §6 and §7 **before** you add any of these:

- a call to an outside service or tool (`gh`, an HTTP API, a vendor CLI);
- a new I/O path between the browser, the daemon and the CLI;
- a watcher or a timer;
- a new panel, or a new place in the ADE that shows a fact (a **shown
  fact**: add its row to §7, with the events that read it again);
- a second way to compute a fact that the product already knows.

Read §9 and [ADR-0072](./adr/0072-the-security-model.md) **before** you add
a path across a trust boundary, a flag or setting that changes what an agent
or a client may do, a secret, or a vendored library.

If §7 names an owner for the fact, get it from that owner. If the fact is not
in §7, it has no owner yet: say so in your plan, and name the one owner you
propose. If a rule in §5 blocks your change, the answer is a decision: an ADR
or an amendment.

The template for a new decision is [adr/TEMPLATE.md](./adr/TEMPLATE.md).

## 2. Constraints and characteristics

**Constraints.** These are never traded against anything:

- **Portability.** Windows, Linux and macOS, all built and tested in CI.
- **Security.** The strongest option is the recommended default, but it is
  opt-in. Ralphy never takes a capability away from the operator. The trust
  zones and the premises are in
  [ADR-0072](./adr/0072-the-security-model.md); the boundaries are in §9.

**Architecture characteristics.** The first three decide trade-offs. When two
of them conflict, the one higher in the list wins, unless an ADR says
otherwise.

| # | Characteristic | Meaning in Ralphy |
| --- | --- | --- |
| 1 | **Recoverability of an unattended run** | The queue keeps moving with no human: limits, idle children, stop, resume. |
| 2 | **Integrity of change** | "Green" means the runner saw the check pass, not that the agent said so. Ralphy never pushes a branch or opens a PR on its own. |
| 3 | **Consistency of the ADE** | What the screen shows is true when it is shown. Stale data is read again on named events. A failed read shows as a failure, never as empty or clean. |
| 4 | Extensibility | New agent vendors, event sinks, hosts and ADE features enter without rework (§6). |
| 5 | Observability and cost | Events, the run snapshot, tokens, prices applied at read time. |
| 6 | Testability | Seams with fakes; every new test is seen red. |
| 7 | Responsiveness of the ADE | Watchers, not polling; no work per request that could be avoided. It limits *how* the ADE reads again, not *whether*. |
| 8 | Operability | Init, install, update, and plain UI text. |

An ADR names the characteristic it protects in its `Protects:` line.

## 3. Style and runtime units

Ralphy is a **modular monolith**: one Rust workspace, one binary. For agents it
is a **microkernel**: `ralphy-core` is the kernel, each `ralphy-agent-*` crate is
a plug-in, and [ADR-0040](./adr/0040-agent-adapter-onboarding-contract.md) is
the plug-in contract. At the crate boundary it is **ports and adapters**
([ADR-0002](./adr/0002-core-agnostic-adapter-boundary.md)).

At runtime the one binary becomes five units that run on their own:

```mermaid
flowchart LR
  B[Browser ADE] -- "HTTP + WS, sync" --> D[Local daemon]
  D -- "Query / Mutate: spawn ralphy and wait" --> C[ralphy CLI child]
  C -- "git, gh" --> G[(repo / forge)]
  D -- "Spawn: detached" --> R[ralphy run]
  R -- "subprocess or PTY" --> V[vendor CLI]
  V -- "hook" --> H[ralphy hook]
  H -. "stop flag file, polled" .-> R
  R -. "run snapshot, watched" .-> D
  C -. "stop sentinel" .-> R
  R -. "usage ledger" .-> D
  D -- "PTY" --> P[console: shell or vendor CLI]
  P -- "hook" --> H
  H -. "agent state file, tailed" .-> D
  D -- "HTTP + WS over loopback or ssh -L" --> Q[peer daemon]
  R -- "event sinks: Telegram, events" --> X[(outside services)]
  D -- "Telegram, release watch" --> X
```

| Unit | Talks to | How |
| --- | --- | --- |
| Browser ADE | daemon | Synchronous HTTP and WebSocket, through the verb registry ([ADR-0036](./adr/0036-workbench-daemon-integration-protocol.md)): reads over HTTP, and one socket per page, `/ws`, with a channel for each console, subscription and streamed verb ([ADR-0082](./adr/0082-the-page-holds-one-socket-and-reads-over-http.md)) |
| Daemon | CLI children, peers, consoles | Spawns `ralphy` for anything that interprets or changes a repo ([ADR-0032](./adr/0032-daemon-mode-supervised-launcher.md), ADR-0036 §3) |
| Run | daemon | **Asynchronous only**: run snapshot, stop sentinel, run lock, ledger ([ADR-0047](./adr/0047-run-state-snapshot-channel.md), [ADR-0054](./adr/0054-cooperative-run-stop.md)) |
| Peer daemon | daemon | Synchronous, versioned peer protocol; the consoles and spawn verbs of a peer go over channels of the peer's page socket `/ws` ([ADR-0052](./adr/0052-local-fleet-federation.md), [ADR-0067](./adr/0067-peers-on-other-machines-through-ssh.md)) |
| Console CLI | daemon | A byte stream on a PTY; lives and dies with the daemon |

Inside the browser ADE, the first-party script is TypeScript
modules; only the vendored libraries are classic scripts
([ADR-0075](./adr/0075-the-workbench-script-is-written-in-typescript.md)).
The daemon's `build.rs` removes the types and the binary embeds the
result. A module exports, and sets a `window.WB<Name>` name only while
markup, another page or a browser check reads it there. Each page loads one
entry module, which imports the rest and creates the page's instances
(`main.ts` for the ADE). The `shell()` Alpine
component in `app.ts` holds the page layout and, for now, most features. A
feature with its own state moves out of it into an Alpine component in its
own file, one feature at a time
([ADR-0073](./adr/0073-the-workbench-script-is-cut-into-alpine-components.md)).
The Hosts dialog (`wb-hosts-dialog.ts`) is the first one, and the first
module. The markup of a component is planned to move into a part
(`wb-foo.part.html`) that `build.rs` puts into the page; the daemon still
serves one complete page
([ADR-0080](./adr/0080-the-workbench-pages-are-built-from-parts.md),
proposed). The page shortcuts are planned to be one list of commands in one
module, which the palette, the help screen and the key hints read; a
terminal gives the page only a chord whose command can run now
([ADR-0087](./adr/0087-the-workbench-keyboard-is-one-command-list.md),
proposed).

## 4. Components and crates

The component names are CONTEXT.md terms.

| Component | Crate / module |
| --- | --- |
| Queue, Run, Planner / Executor, Verify gate; the Review gate (planned, [ADR-0077](./adr/0077-a-reviewer-can-only-veto-a-green-issue.md)); the Coordinator (planned, [ADR-0111](./adr/0111-a-coordinator-agent-drives-an-unattended-run.md)); the store of work items (planned, [ADR-0112](./adr/0112-ralphy-keeps-the-state-of-work-items-in-its-own-store.md)) | `ralphy-core` (`runner`, `blocked`, `verify`, `plan`, `handoff`) |
| Agent contract (the port) | `ralphy-core::agent` |
| Adapter | one `ralphy-agent-*` crate per vendor |
| Adapter support, Outcome classifier | `ralphy-adapter-support` |
| Forge access | `ralphy-core::github` (the only GitHub code; see §6) |
| Change set, Sync status, Working-tree operations | `ralphy-core` (`changes`, `sync`, `worktree`, `git`) |
| Read-only git facts | `ralphy-git-read` |
| Telegram bot client, and the parsing of a config it is given (the caller opens the sealed token, [ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md) D3) | `ralphy-telegram`; the path, `<store>/telegram.toml`, and the one-time copy of the old file: `ralphy-daemon::telegram_state` |
| Cloud storage (the port) and each storage provider ([ADR-0103](./adr/0103-cloud-storage-keeps-copies-in-an-account-the-operator-owns.md)) | `ralphy-cloud-storage` (port); one `ralphy-storage-*` crate per provider, the first `ralphy-storage-gdrive`; wired by `ralphy-cli` into `DaemonConfig`; the vault space in `ralphy-daemon/src/vault/cloud.rs` |
| Event bus, Event sink | `ralphy-core::emit`; sinks in `ralphy-cli` (`ui`, `telegram`, `events`) |
| Run snapshot | `ralphy-run-snapshot` (format); written by `ralphy-cli`, read by `ralphy-daemon` |
| Usage ledger, Priced usage, Usage scan | `ralphy-core::ledger`, `ralphy-pricing`, `ralphy-usage-scan` |
| Settings | `ralphy-core::settings` |
| Daemon verb registry, file tree, consoles, desk, auth, fleet | `ralphy-daemon` |
| Release watch | `ralphy-release` |
| Composition root (names every vendor, wires everything) | `ralphy-cli` |
| ADE UI | `crates/ralphy-daemon/assets/ui/` |
| Process and PTY helpers; the lock and the rename of a file that two processes write | `ralphy-proc-util` (`shared_file`; in `ralphy-core`, `agent_worktrees/record.rs` and `model_recovery.rs` still have their own copy), `ralphy-pty` |
| Container engines: the engines of a host, the client of an engine, the list of its engine containers, its events and its load samples (built); their images, volumes and networks, the removal of each and the pull of an image (built) ([ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md)) | `ralphy-containers`, a leaf crate that may use `ralphy-proc-util`; `ralphy-daemon` uses it (`containers.rs`) |
| The load of a machine: CPU and memory (built), and its disks, network, GPU, processes and listening ports (planned, [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md)) | `ralphy-machine`, a leaf crate used by `ralphy-daemon`; the process table: one reader per platform in `ralphy-proc-util`; the sampler type, the machine module (history, memory state, disk check, `machine` channel) and the shared peer subscription (`peer/`) in `ralphy-daemon` |
| Tray: the icon, its menu and the app window (accepted, [ADR-0097](./adr/0097-the-tray-starts-the-daemon-and-opens-the-workbench.md)) | `ralphy-tray`, wired by `ralphy-cli`; it reads the daemon state and stops the daemon through their owners in `ralphy-cli/src/daemon` |
| Timestamp forms: the four written forms and the RFC 3339 and RFC 2822 readers; the zone of the machine, and a wall-clock time as an instant (accepted, [ADR-0096](./adr/0096-one-crate-owns-the-timestamp-forms.md)) | `ralphy-time` ; in the ADE page, `wb-time.ts` shows an instant as a local time |
| Numbers in the ADE page, in the format of the browser ([numbers.md](./design-system/numbers.md)) | `wb-number.ts` |
| Wording catalog, Text domain ([ADR-0078](./adr/0078-one-wording-catalog-for-every-surface.md)); Failure (planned) | the format in `ralphy-wording` (real, and read by `ralphy-cli` and, as a JSON module, by the ADE); the text in `assets/wording/<text-domain>.json`; the enum of each text domain in the crate that owns its facts |

## 5. Allowed edges

"Check" names the code that fails when the rule breaks. "None" is a known gap.

| Rule | Decided by | Check |
| --- | --- | --- |
| `ralphy-core` depends on no `ralphy-agent-*` crate and not on `ralphy-adapter-support` | ADR-0002 | `core_and_adapters_keep_their_dependency_edges` (`crates/xtask/tests/crate_dependencies.rs`) |
| No adapter depends on another adapter | ADR-0002, ADR-0040 | the same test |
| `ralphy-pricing` and `ralphy-release` are leaf crates; each may use the leaf `ralphy-time` | ADR-0034, ADR-0056, ADR-0096 | the same test |
| `ralphy-git-read` is a leaf crate | ADR-0069 | the same test |
| `ralphy-telegram` is a leaf crate | ADR-0085 D14 | the same test |
| A leaf crate reads no secret file; only the sealing module of `ralphy-daemon` reads or writes a **sealed secret** ([ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md) D2, D3) | [ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md) | `only_sealed_names_the_sealed_files` (`crates/ralphy-daemon/src/tests/sealed_files.rs`) |
| `ralphy-containers` is a leaf crate that may use `ralphy-proc-util`, and no other package depends on `bollard` | [ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md) D1 | `core_and_adapters_keep_their_dependency_edges` and `only_the_containers_crate_depends_on_bollard`, over the full `cargo metadata` graph (`crates/xtask/tests/crate_dependencies.rs`); `cargo deny check bans` (`bollard` in `deny.toml`) |
| `ralphy-machine` is a leaf crate that may use `ralphy-proc-util`, used only by `ralphy-daemon`; no crate depends on `sysinfo` | [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md) D2, D3 | `core_and_adapters_keep_their_dependency_edges` (`crates/xtask/tests/crate_dependencies.rs`); `cargo deny check bans` (`sysinfo` in `deny.toml`) |
| `ralphy-cloud-storage` is a leaf crate; `ralphy-daemon` depends on no `ralphy-storage-*` crate; no storage adapter depends on another | [ADR-0103](./adr/0103-cloud-storage-keeps-copies-in-an-account-the-operator-owns.md) D1, D2 | `core_and_adapters_keep_their_dependency_edges` |
| `ralphy-wording` is a leaf crate, and the daemon still does not import `ralphy-core` to read a wording | ADR-0078 | the same test, and `wording_depends_only_on_serde` (`crates/xtask/tests/crate_dependencies.rs`) |
| `ralphy-tray` is a leaf crate, and `ralphy-daemon` does not depend on `ralphy-tray`; `ralphy-cli` gives the tray the owner of each fact | ADR-0097 D1 | `core_and_adapters_keep_their_dependency_edges` (`crates/xtask/tests/crate_dependencies.rs`) |
| The daemon links no vendor crate and does not import `ralphy-core` | ADR-0032 §10 | `daemon_manifest_has_no_vendor_dependency` (`crates/ralphy-daemon/src/roster.rs`) and `core_and_adapters_keep_their_dependency_edges` (`crates/xtask/tests/crate_dependencies.rs`) |
| No `tokio` or `reqwest` in the CLI; the async stack stays in the daemon | ADR-0032 | `cli_manifest_pins_ureq_excludes_reqwest_tokio` (`crates/ralphy-cli/src/pricing.rs`) |
| The daemon may observe the working tree as bytes; anything that interprets or changes a repo is a `ralphy` invocation, except read-only git facts through `ralphy-git-read` (ADR-0069) | ADR-0036 §3 | None yet |
| The daemon reads git facts only through `ralphy-git-read`, and runs no git of its own | ADR-0069 | `spawn_sites_match_the_baseline` (`crates/xtask/tests/ratchets/`): its baseline has zero sites in `crates/ralphy-daemon/src` and `crates/ralphy-usage-scan/src`; `every_read_is_on_the_read_only_list` (`crates/ralphy-git-read/src/lib.rs`) for the read-only half |
| The browser reaches only the daemon, and a new capability is a verb in the registry, not a new route | ADR-0036 §1 | The CSP's `connect-src 'self'` (`crates/ralphy-daemon/src/routes/headers.rs`), held by `every_response_carries_the_security_headers` (`crates/ralphy-daemon/src/tests/`); the verb half has no check yet |
| A verb that changes a container engine is of the class Engine and under `engine.`, and no other verb is; only an operator session may call it (built: start, stop, restart, reveal, the sizes of volumes, the four that remove, and the two that stop a removal and close its result) | [ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md) D10, D12 | `every_engine_verb_is_under_the_engine_name_space` (`crates/ralphy-daemon/src/dispatch/tests/engine.rs`); `a_bearer_is_refused_every_engine_verb` (`crates/ralphy-daemon/tests/containers/operations.rs`) |
| Run → daemon is asynchronous only | ADR-0047, ADR-0054 | Behaviour tests only |
| Only the event vocabulary in `core::emit` reaches the decoders | ADR-0039 | `every_decoder_arm_has_a_pin` (`crates/ralphy-cli/src/runstate/capture/tests.rs`) |

## 6. External dependencies

[ADR-0068](./adr/0068-external-products-stay-behind-ralphy-contracts.md)
sorts every outside dependency into three classes.

**Replaceable products.** A product's meaning lives only in its adapter. Code
outside the adapter uses Ralphy's words.

| Product | Adapter (the only place its meaning may live) | Known coupling outside it (contained, must not grow) |
| --- | --- | --- |
| GitHub, as the **Forge** | `ralphy-core::github` | the `ralphy_core::github::` items used from `ralphy-cli` (the forge ratchet in §8 holds the count); label names and body conventions in `runner`, `acceptance`, `blocked`; `gh issue view` in the prompts |
| Agent CLIs | one `ralphy-agent-*` crate each | the vendor enums the ADR-0040 inventory lists |
| models.dev | `ralphy-pricing` | — |
| Telegram | `ralphy-telegram` (client and config); the notifier of a run in `ralphy-cli/src/telegram`; the message of a console in `ralphy-daemon/src/attention/telegram.rs` (an outgoing call from the daemon to `api.telegram.org`, with the bot token, on the attention tick) | — |
| GitHub Releases (Ralphy's own distribution) | `ralphy-release` | — |
| Container engines: the Docker Engine API (Docker, Windows containers, Podman, and the engine inside a `wslc` session through an engine tunnel) and the `wslc` CLI ([ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md)) | `ralphy-containers`: the only crate that names `bollard` or builds a `docker`, `podman` or `wslc` command line | — |
| Google Drive, as a **Storage provider** | `ralphy-storage-gdrive`, behind the `ralphy-cloud-storage` port ([ADR-0103](./adr/0103-cloud-storage-keeps-copies-in-an-account-the-operator-owns.md)) | — |

**Platforms.** An open standard, used directly, but by one owner.

| Platform | Owner |
| --- | --- |
| git | `ralphy-core` for anything that changes a repo; `ralphy-git-read` for read-only facts ([ADR-0069](./adr/0069-git-facts-have-one-definition.md)) |
| ssh | the **Peer tunnel** (`ralphy-daemon/src/peer`) and `ralphy host` (`ralphy-cli/src/host`) |
| ssh-keygen, for the **peer key** ([ADR-0110](./adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md) D3) | `ralphy-daemon::peer::key`, called by `ralphy host` and the first sealing |
| PTY | `ralphy-pty` |
| OS schedulers and service managers | `ralphy-cli` (`schedule`, `daemon`) |
| OS performance and socket interfaces (PDH, IP Helper, `/proc`, `sock_diag`, `sysctl`, IOKit) and NVML, a vendor library loaded at run time from its system path (planned, [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md)) | `ralphy-machine`; the process table: the `process` module of `ralphy-proc-util` |
| OS protection of the **store key**: DPAPI, `systemd-creds` and the machine binding (`gethostuuid` on macOS, `findmnt` on Linux), and the Ralphy binary for Windows called from WSL ([ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md)) | the sealing module of `ralphy-daemon`, next to `owner_only` |
| HTTP, CloudEvents | the component that owns the call (`ureq` in the CLI, `axum`/`hyper` in the daemon; the daemon's calls outside the machine go through `ralphy-release` and `ralphy-telegram`, both `ureq`) |

**Extension points.** Agent vendor (ADR-0040), event sink (a `tracing` layer
in the CLI; core only emits), host and peer (ADR-0052, ADR-0067), and an
ADE feature (a verb in the registry, ADR-0036), and storage provider
([ADR-0103](./adr/0103-cloud-storage-keeps-copies-in-an-account-the-operator-owns.md) D1). The forge is **not** an
extension point: it follows the product rule until a second forge is real.

## 7. Fact index

Where each fact lives, how to get it, and where it must **never** come from.
Verbs are daemon verbs; subcommands are `ralphy` subcommands.

"Read again on" applies to a **shown fact** (CONTEXT.md) and uses the event
numbers of [ADR-0070](./adr/0070-the-workbench-shows-only-what-it-has-read.md)
D2: 1 push from the owner, 2 the socket opens again, 3 the tab becomes
visible, 4 login, 5 the reply to the operator's own action, 6 a periodic read
while the tab is visible, 7 a read of a peer project failed (peer state only). Every shown fact reads when its panel opens. A new
panel adds its row here before it adds code.

| Fact | Owner | How to get it | Never from | Read again on |
| --- | --- | --- | --- | --- |
| Issue state, labels, open issues | Forge access (`ralphy-core::github`) | `ralphy issues --format json [--board]`; verbs `board.list`, `issue.show` | a new `gh` call outside the adapter; label rules re-written in the UI | 2, 3, 4, 5; 6 every 120 s (the forge cannot push) |
| Working trees of a repo: **Checkouts**, **Agent worktrees** and their origin ([ADR-0100](./adr/0100-agent-worktrees-stay-inside-the-project.md)) | `ralphy-core::checkouts`; the origin record in `.ralphy/` of the primary | `ralphy worktree list --format json` (verb `worktree.list`, field `trees`); `ralphy worktree gc [--dry-run]` (verb `worktree.gc`) | a second parse of `git worktree list` or a list kept by the daemon | when the project menu or the Worktrees modal opens; 5 |
| Shells that start on this Windows machine (planned, [ADR-0101](./adr/0101-windows-without-powershell-shells-are-probed.md)) | the **shell probe** in `ralphy-proc-util`; the daemon keeps its result from startup | `ralphy doctor`; the Daemon section of Settings | a path lookup alone (a program found is not a program that starts); a probe written in an adapter | when the Settings dialog opens; 5 |
| The **protection level** of a **daemon** ([ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md) D7) | the sealing module of `ralphy-daemon`, which reads the header of the **store key**; the daemon reads it at start and keeps it | `ralphy doctor` (with no daemon running, it calls the same function); the Daemon section of Settings, only when the level is Owner-only | trying the mechanisms again; a level the ADE computes | when the Settings dialog opens; 5 |
| Which hosts still hold the old public line of the **peer key** while it is replaced ([ADR-0110](./adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md) D6) | the replacement record of `ralphy-daemon::peer::key`, written by the first sealing and the host flow | `ralphy doctor`, which reads the record with no daemon | a list kept by the ADE; an attention item; a host left out because it was removed while it did not answer | when the record changes; 5 |
| Queue order, blocked-by | `ralphy-core::blocked` | the queue snapshot (`ralphy issues`) | a re-sort in the UI | with the board |
| **Change set**, dirty tree | `ralphy-core::changes`; the dirty bit on `/api/repos` is `ralphy-git-read::dirty`, by the same `.ralphy/` rule | `ralphy changes list --format json`; verb `changes.list` | a second `git status`; a dirty bit from a read cheaper than `status` that no test proves gives the same answer (ADR-0069 amendment A4) | 1 `changes.dirty`, 2–5; 6 every 50 s while the Changes panel is open, because an edit made outside a run has no push yet |
| Current branch (**Sync status**) | `ralphy-git-read` (`Head`, re-exported by `ralphy-core::sync`) | `ralphy sync status --format json`; verb `sync.status`; `head.dirty` push; `head` on `/api/repos` | reading `.git/HEAD` yourself | local repo: 1 `head.dirty`, 2–5. Peer repo: 2–5, and 6 with the Changes panel (no `head.dirty` from peers) |
| Local branches of a repo, the default branch, and the branches merged into it (#1495) | `ralphy-core::git` (`local_branches_held`, `default_branch`, `merged_branches`) | `ralphy branch list --format json`; verb `branch.list` (fields `branches`, `default`, `dates`, `merged`) | a sort or a merge test in the UI; the name `main` taken as the default | 5: the Switch branch dialog reads it each time it opens |
| **Ignored path** | display: the daemon file tree (`tree/ignored.rs`); acting on files: `git check-ignore` in core | display: verb `tree.list`, field `ignored`; files: the core carry | the forge (`gh` has no view of the working tree) | with the tree |
| File tree and file contents | the daemon file tree (`ralphy-daemon/src/tree.rs`) | verbs `tree.list`, `tree.find`, `tree.grep`, `file.read`; `tree.dirty` push | a walk from the UI | 1 `tree.dirty`, 2–4 |
| **File bytes** and the entries of an archive, for a **file viewer** (planned, [ADR-0091](./adr/0091-the-file-viewer-reads-the-file-bytes.md)) | the daemon file tree, on the daemon that holds the project | the file bytes route of ADR-0091 D2 (with `Range`; a peer project through the local daemon, D6); verb `file.entries` | `file.read` or `file.image` in a viewer; a file fetched whole by a script to list or play it | 5: the viewer reads when its tab opens, and again when the file changes on disk (1 `tree.dirty`) |
| **Vault** entries, **vault secrets** and their versions (planned, [ADR-0092](./adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md)) | the daemon that holds the checkout (a peer's checkout: the peer's daemon); the open key in its store | the vault routes: the operator session (a peer's checkout: relayed by the daemon the page talks to, with a relay grant, ADR-0092 D3a, D10a), and the `ralphy vault` CLI on the same host (ADR-0092 D10) | a read of `.ralphy.vault` outside the daemon; a console token, a peer token without a relay grant or an MCP tool; a copy of the vault on the daemon that relays | when the modal opens, and on each new version |
| **Cloud copies** of a cloud space, their versions and conflicts; the connection state of the storage provider ([ADR-0103](./adr/0103-cloud-storage-keeps-copies-in-an-account-the-operator-owns.md)) | the daemon, through the port it was given (`DaemonConfig.cloud_storage`); the vault space rules in `vault/cloud.rs`; the refresh token in the adapter, in the daemon store | the daemon's Settings → Cloud storage routes and the vault modal; the list comes from the provider's `list` and each `meta.json` | a list kept in the page; a provider call from the page or the CLI; a shared index file in the provider | when Settings → Cloud storage or the Restore list opens; 5; the vault modal on each send |
| Size and kind of a file or a folder (the Properties dialog) | the daemon file tree (`ralphy-daemon/src/tree/`) | verbs `file.stat` (one path, at once) and `tree.size` (one folder, within a budget of 5 s or 200,000 entries) | a sum of `tree.list` replies in the UI; a second walk in the page | 5: the dialog reads when it opens, and again each time it opens |
| Run state | the **Run snapshot** (`.ralphy/runstate/<runid>.json`); after the run, its final snapshot in its run folder (`.ralphy/runs/<stamp>/snapshot.json`), written by the same run | verb `runs.list`; `runs.dirty` push; the final snapshot through `ralphy_run_snapshot::read_final` | parsing run logs or console output | 1 `runs.dirty`, 2–4 |
| Token usage | the ledger (`~/.ralphy/usage/`) for runs; the **Usage scan** for interactive use, kept in `~/.ralphy/usage/interactive/` ([ADR-0104](./adr/0104-the-daemon-keeps-the-interactive-usage-it-scans.md)) | `ralphy usage`; `/api/usage`, `/api/spend` | a stored USD value; per-file totals kept on disk, or a vendor session id in a reply (the scan keeps them in memory only, ADR-0033 amendment of 2026-12-10) | 3, 4; the daemon scans and keeps the snapshots every hour on its own |
| Wording of a fact (a value's text and icon, a failure's text) | the text domain that owns the fact: `assets/wording/<text-domain>.json` and its enum (planned, ADR-0078) | the JSON import in the ADE; `failure.text` in a daemon reply; the owner crate in Rust | a table written by hand in a surface; text parsed out of CLI output | with the build |
| Price of a model | `ralphy-pricing`, applied at read time | `ralphy usage`, the Spend view | a price written into the ledger | with token usage |
| **Plan quota** (Codex only so far, [ADR-0098](./adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md)) | the daemon of the environment where the vendor CLI is installed (`ralphy-daemon/src/quota.rs`); the read-out code in that vendor's adapter, run through `ralphy quota read <agent> --format json`; the last reading of each agent in `<store>/quota-readings.json`; on or off by `plan_quota` in `<store>/daemon.toml` | `GET /api/quota?repo=<repo key>` and `GET /api/quota?local=1`, which answer the stored **quota reading** and never wait for a read; the roster field `quota` on `/api/agents`; for a peer's project, the daemon the page talks to asks `GET /api/quota?local=1` of only the peer that holds it (`routes/api_quota/peer.rs`, 2 s), and no answer gives no reading | a count of **tokens**; a vendor API called with a token from disk; a local reading shown for a peer's project; a read-out that a request waits for | 3, 4; 6 every 60 s while the tab is visible and a project is open |
| Settings | `ralphy-core::settings` (`.ralphy/settings.json`) | `ralphy config get --json`; verb `config.get`; a change goes through `Settings::update`, which holds the lock `settings.json.lock` beside the file, or beside its target when it is a link | a new reparse in the daemon (three exist, each pinned by a test); a load and a `save` with no lock | 3, 4, 5 |
| Desk layout | the daemon (`desk.rs`; a PUT is a list of **desk changes** applied by `desk/apply.rs`, and each reply carries `rev`) | `GET` / `PUT /api/desk`; the browser sends changes only through `wb-desk-sync.ts` | browser storage (only the per-client view lives there, `wb-client-view.ts`); a whole record or a whole desk in a PUT | 1 `desk.dirty`, 2–5 |
| **Desk history** | the daemon (`desk/history.rs`) | `GET` / `POST /api/desk/history` | a copy of the desk kept in the browser | when the Settings section opens; 5 |
| **Fence** membership (the squad) | today the browser computes it from the desk rects (`fenceMembership` in `wb-geometry.ts`); [ADR-0076](./adr/0076-agents-in-a-fence-form-a-squad.md) D2 (proposed) makes the daemon desk the owner of the squad fact; the browser keeps the same rule only for gestures, held to the daemon by one shared fixture | the desk layout | a squad decision taken from the browser's own answer | with the desk layout |
| Consoles, console agent state | the daemon (`session/`, `agent_state.rs`) | `/api/sessions` (its header `x-ralphy-unanswered` names the peers the list did not hear from); a session's repo key is the repo id it was launched under, which never changes ([ADR-0099](./adr/0099-the-repo-id-is-fixed-the-project-identity-is-an-attribute.md)), and close and reattach compare that key; their optional `daemon` selects the session host from `daemon_id`, independently of the project prefix, without fallback (ADR-0036); channel 0 of the page socket `/ws` | a peer missing from the list read as "no sessions there" | 1 `sessions.dirty`, 2–4; 6 every 30 s while a peer is listed (peers do not push their sessions); a `working` that ages into `unknown` pushes too |
| The screen of a console and its **Session size** (planned, [ADR-0079](./adr/0079-the-daemon-keeps-the-console-screen.md)) | the daemon that hosts the session: one terminal emulator per session (`session/screen.rs`) | the **Screen snapshot** in the replay frame of an attach; the `session-size` frame | the raw ring replayed at another width; a watcher's own box size | on attach (2, 3); `session-size` after every accepted resize |
| The processes of each console, their kind (part of the agent or a **work process**) and their cost; the console's **container mode** (built; the per-process detail of a peer's console and the push are planned, [ADR-0088](./adr/0088-the-daemon-keeps-a-process-registry-per-console.md)) | the daemon that hosts the session: its **process registry**, one container per console (a job object, a delegated cgroup, or a process group) | `/api/sessions` (the summary per console); `ralphy console list`, `show` and `processes`; the per-process detail only while a process view is open, through a remote observer for a peer's console | a process list or a CPU reading taken by the page or the CLI; a scan of the whole process table; a PID used as an identity | events always; a resync of each container every 60 s, when a view opens and before an action; a peer pushes its summary with a revision, and the 30 s read is the resync; samples only while an observer asks |
| Whether a console is **active** or **inactive**, whether its conversation can **Continue**, its **idle blockers**, when the daemon puts it to sleep by itself, and when a console starts, also by itself after a daemon start ([ADR-0083](./adr/0083-an-idle-console-is-suspended-then-hibernated.md), amendments of 2026-12-20, 2026-12-22, 2026-12-23, 2026-12-28 and 2026-12-30: the start queue, the custody record, the conversation id of Claude, agy, OpenCode and Codex, the actions, the blockers, the idle-time trigger and the automatic start are built) | the daemon that hosts the session: its policy over the **process registry**, its custody record under `~/.ralphy/` (conversation id, screen, whether it is still to start, the daemon whose desk has the record, the daemons whose desk says Always on) and its one start queue | `/api/sessions` (the state, `deactivation`, and `automatic_sleep`: when, or the first blocker); `/api/sessions/action` (the main action of an inactive console, and the idle time that ended it); `POST /api/sessions/deactivate` and `/api/sessions/start`; `/api/sessions/screen` (a saved screen; a peer console's screen is asked of its peer through the peer client); `GET /api/sessions/idle` and `POST /api/sessions/idle/deactivate` (the consoles of this daemon that nothing holds now); `ralphy console deactivate`, `continue`, `new` and `auto-sleep`; the custody record on daemon start; `POST /api/peer/desk-records` (the daemon that has the desk tells a peer its records and which are Always on, every minute, and at once when one leaves the desk or its Always on changes); `keeps_always_on` in `/api/about` and `/api/fleet` (whether a peer does this) | a state or a blocker worked out in the page; a console started by a page load | with the console list; the container totals and one pass over the consoles every 30 s while the automatic sleep is on |
| **Attention requests** ([ADR-0085](./adr/0085-the-daemon-keeps-one-attention-list.md)) | the daemon that hosts the source (`attention.rs`): its consoles' agent state and the run snapshots of its registered repos; only dismissals are stored | `GET /api/attention` (its header `x-ralphy-unanswered` names the peers the list did not hear from): the attention list of each daemon, joined across peers by the daemon the page talks to, as `/api/sessions` | a list worked out in the page; a run's state read from its log | 1 `attention.dirty` (the daemon reads the run snapshots every 3 s and pushes when the list changes), with the console list, 2–4 |
| Attention dismissals ([ADR-0085](./adr/0085-the-daemon-keeps-one-attention-list.md) D12) | the daemon (`attention/dismissals.rs`): `<daemon store>/attention-dismissed.jsonl`, append-only, one `{"id","ts","since"}` line per dismissed request, owner-only | written only by `POST /api/attention/dismiss`; a peer's request is dismissed on its peer, which writes its own file; read when the list is worked out | a dismissal kept in the page or in the browser storage; a second writer of the file | when the operator dismisses a request |
| Operator presence ([ADR-0085](./adr/0085-the-daemon-keeps-one-attention-list.md) D14) | each daemon, from its own pages (`presence_board.rs`); in memory only | each page sends `presence.report` on `/ws` (`wb-presence.ts`): visibility changes, the first input after a quiet minute, each minute while visible; a peer's presence travels to its main daemon as `"present"` on the peer's `?local=1` attention reply | a guess from the page's socket alone; a report kept on disk; a presence route between peers | the page reports; the daemon reads it, and each peer's, on each attention tick |
| Telegram state ([ADR-0085](./adr/0085-the-daemon-keeps-one-attention-list.md) D14) | each daemon (`telegram_state.rs`), from the Telegram config of its store (`<store>/telegram.toml`, ADR-0007 D2 amendment of 2026-11-03), read again each time, and from the claim of its main daemon (`POST /api/telegram/main`, sent on the peer link by `peer/telegram_claim.rs`), which wins while it is less than 3 minutes old. Whether a daemon's machine has a bot (`own_bot`) is in its `?local=1` attention list; the main sends the run requests of a peer that says `false` | `GET /api/telegram`, joined across peers (`?local=1` for one daemon), with the reason of an `off` state and the peers that did not answer; `ralphy doctor` and Settings → Telegram (`wb-telegram-setup.ts`, which reads and sets the bot of one daemon through `/api/telegram/bot`) ask the running daemon | the page reading the config; the CLI's own reading of the config while a daemon runs; each daemon guessing from its config alone; a store other than the operator's reading the old config file | when `ralphy doctor` runs, and when Settings → Telegram opens or is refreshed; the main claims every minute |
| Whether the daemon of this account runs | `describe::answers` (`crates/ralphy-cli/src/daemon/describe.rs`); `describe` in the same file applies the same liveness rule | `ralphy daemon status`; the tray's poll through `describe::answers` | a probe of the tray's own state; a process list | every 5 s; 500 ms while the tray is starting the daemon (the tray) |
| Whether a shutdown of Windows ended the last daemon ([ADR-0097](./adr/0097-the-tray-starts-the-daemon-and-opens-the-workbench.md) D5) | the daemon (`shutdown_mark.rs`): the `ended-by-shutdown` file of the store, written when its hidden window hears the end of the session (`serve/session_end.rs`) and removed at its next start | `shutdown_mark::is_set_in`; the tray's poll | a guess from the pid file or from the consoles | with the tray's poll, while no daemon answers |
| Whether the user wants the tray at login ([ADR-0097](./adr/0097-the-tray-starts-the-daemon-and-opens-the-workbench.md) D20) | `tray/login_choice.rs` in `ralphy-cli`: the `tray-login` file of the store | `login_choice::load`; `ralphy tray install`, `ralphy daemon install` and `ralphy daemon uninstall` write it | whether the login entry exists, which a removal by hand also changes | when an install runs |
| Whether the tray of this account runs ([ADR-0097](./adr/0097-the-tray-starts-the-daemon-and-opens-the-workbench.md) D23) | the tray, which holds the `tray.lock` file of the store while it runs (`ralphy-tray/src/single.rs`) | `ralphy_tray::is_running`; `ralphy daemon status` | a process list; the icon settings of Windows | when a command asks |
| Shell environment state: whether the daemon resolved the operator's shell environment, why not, and the names it adds | the daemon (`shell_env/cache.rs`), from the login shell on Linux and macOS and the registry on Windows, read again when its files change | `GET /api/shell-env`, session gated, names and never values; `ralphy doctor` asks the running daemon | the CLI resolving the shell itself, which would report the doctor's own environment; any reply that holds a value | when `ralphy doctor` runs |
| Projects, peers and their state; the project name; the open project | the daemon (`registry.rs`, `peer/`, `fleet.rs`); the name is `registry::project_name`. An entry is keyed by its **repo id**, which never changes; its **project identity** is an attribute (planned, [ADR-0099](./adr/0099-the-repo-id-is-fixed-the-project-identity-is-an-attribute.md)). In the page, the Alpine store `projects` holds the list and the open project: it is written only by its own methods and read by every part of the page (ADR-0073) | `/api/repos`, `/api/fleet`; the field `name` | a name worked out in the UI from the slug or the path; a second git read of the same repo at the same time (one read is shared by every caller and kept up to 5 s, and a change push drops it, ADR-0069 amendment A1–A3; planned: `/api/repos` answers within 800 ms, and a row not read in time carries its last value, `read_at` and `current: false`, then `repos.dirty` follows; a repo whose reads take over 250 ms is read every 60 s off the request path; a peer's answer is shared for 1 s) | 1 `repos.dirty` / `peers.dirty` (the daemon stats its stores and the Git config of hash-keyed registered roots every 2 s; config changes invalidate the read, which alone self-heals project keys), 2–5; 6 every 30 s while a peer is listed (peer reachability); 7 a read of a peer project failed (peer reachability) |
| **Neighbors** of a **shared host** (ADR-0032 amendment of 2026-11-30, S7) | each neighbor answers for itself on `GET /api/neighbor`; the daemon that serves the login page asks the other ports of the range on `127.0.0.1` and serves the list on `GET /api/neighbors` | the neighbor list of the login page, through that daemon | a port probe from the page; a list stored in a file that every account can write | when the login page opens; the daemon keeps the answer 30 s |
| **Devices** and the **audit log** | the daemon (`audit.rs`, `device.rs`) | `GET /api/audit/devices`, `GET /api/audit/events`; the verbs that change state, on a `spawn` channel of `/ws` or `POST /api/command`, and the console launches and take-overs on a `console` channel of `/ws`, are recorded by the daemon itself; the page reports its facts once per load to `POST /api/device/facts` (`wb-device.ts`) | a device list kept in the browser; an address lookup service (ADR-0074 D7) | when the Settings section opens; 4 |
| Login notices: a login used from a device other than the one that signed in | the daemon (`audit.rs`, `audit/logins.rs`): the `login_other_device` lines of the audit log, less the pairs a `login_notice_dismissed` line names, the logins on the revoked-login list, and the lines 30 days old or older | `GET /api/audit/logins/notices`; a dismissal only through `POST /api/audit/logins/dismiss`, which writes the `login_notice_dismissed` line | a notice list kept in the page or in the browser storage; a second notices file; a timer that reads the list | 1 `logins.dirty` (after a `login_other_device` line, a dismissal and a revoke), 2, 4 |
| The update that changes the binary of this daemon, and how it ended ([ADR-0056](./adr/0056-release-communication-and-the-update-watch.md) §13) | the process that runs the update, `ralphy update --apply` | `update_record` in `ralphy-daemon`, from the CLI and from the daemon at its start | `update.log`; the process id in `daemon.pid` | 1 |
| The **first-run setup**: pending or done, the steps done or skipped, and its **setup code** ([ADR-0102](./adr/0102-the-first-start-names-the-daemon-and-the-ade-finishes-the-setup.md)) | the daemon store, through `ralphy-daemon/src/setup.rs`; the daemon writes the state at its first start and deletes the code when the setup is done | `ralphy daemon status` (the state, and the setup link while pending); `GET /api/setup/status` (pending, the next step, and whether this page holds the setup cookie; no setup cookie needed, the bind policy still applies); `POST /api/setup/open` (the setup cookie with no code, behind the bind policy, refused on the setup gate); the other setup routes, behind the setup cookie (planned) | a flag in the browser storage; the code in a log line, a query string or a request path | when the page loads; 1 `setup.dirty` (after `POST /api/setup/finish` and `POST /api/setup/dismiss`), 5 |
| Ralphy release version | `ralphy-release` | `/api/release`; the build id in the presence frame (ADR-0070 D6) | — | 3; a build id that differs reloads the tab (D6) |
| Order of two Ralphy builds, and the version that this computer sends to a host ([ADR-0067](./adr/0067-peers-on-other-machines-through-ssh.md) amendment of 2026-12-29) | `ralphy-release` | `order` and `version_to_send`, from the daemon and from the CLI | a compare of version text in the page, the daemon or the CLI | — |
| Ralphy version of a **peer** (ADR-0067 amendment of 2026-12-29, V1) | the daemon of that peer | `/api/about` of the peer, read with each read of the fleet; the page reads it on `/api/fleet` | the peer protocol version; an SSH session | with the peers |
| Whether a host can be updated, and what the operator is asked (ADR-0067 amendment of 2026-12-29, V5) | the rule in `ralphy-cli/src/host/update_rule.rs`, from the facts that the host answers with `ralphy update --checklist` | the output of `ralphy host update`, which the update job keeps for the page | a second rule in the page or in the update job | with the update job |
| The **update job** of the hosts ([ADR-0067](./adr/0067-peers-on-other-machines-through-ssh.md) amendment of 2026-12-29, V8 and V9), with this computer first in Update all | the daemon that serves the ADE, in `ralphy-daemon/src/update_job.rs`, kept in `<store>/update-job.json`; the result of each host is in the store of that host | `GET /api/updates`; the verbs `host.update` (start, or the answer to a question) and `host.update.stop`, for an operator session only | the memory of the page; a pid of the child; an SSH session of the daemon | 1 `updates.dirty`, 2–5 |
| **Engine containers**, images, volumes and networks of a host, and the state of each **container engine** ([ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md); built: the engines and engine containers of the daemon's own machine and of its peers, with the detail, the origin, the logs, the operations, the removal and a shell of a container, the pull of an image, and the lists of images, volumes and networks) | the daemon of that host, through `ralphy-containers`; a peer's, through the peer's daemon | `GET /api/containers` (built: it joins the peers, and the header `x-ralphy-unanswered` names those that did not answer; a caller with a bearer reads with `?local=1`, its own machine only; a search of the engines is used for 60 s, or 5 s when an engine failed in a way that can pass, or made new with `fresh=1`, and the daemon makes it again every 60 s while it has a subscriber; the end of a shell in a container, and its three tries after a failure, can make one with no subscriber; `only=state` answers the switch with no search; `containers` in `<store>/daemon.toml` turns it off; `kind=images`, `volumes` or `networks` answers that list, and `kind=counts` the numbers of the three, which a page asks for at most once every 5 s); the `containers` socket channel of `/ws` at `list`, with `containers.dirty` and `containers.load` (built, with the frames of a peer forwarded by the page's daemon; ADR-0105 D13), and at `logs`, with the log frames of one container (built, of a peer too); `GET /api/containers/detail`, with the same `kind` for an image, a volume or a network, and `GET /api/containers/origin` (built, of a peer too); `GET /api/containers/removal`, what a removal would take (built, of a peer too, for an operator session only); the Engine verbs `engine.container.start`, `.stop`, `.restart`, `.reveal` (the values that a detail marks; its audit line holds no value), `engine.volume.size`, `engine.container.remove`, `engine.containers.remove`, `engine.volumes.remove` and `engine.networks.remove` (the daemon owns these removals: each list has their progress and what they left), `engine.removal.cancel`, `engine.removal.close`, `engine.compose.remove` and `engine.image.remove` (built), each with one line in the audit log of the daemon that runs it (relayed to a peer too); a console with `engine_shell` or `engine_pull` on `/ws` (built, relayed too) | an engine call from the page or the CLI; a list kept in the page; a missing peer or engine read as "no containers" | 1 `containers.dirty` (from the engine events, only while a daemon has a subscriber; a peer's through the page's daemon), 2–5; load every 5 s while the view is visible; a limited engine is marked dirty every 30 s, and a watched one is checked with a `ping` every 60 s |
| Load of a machine: CPU and memory, and their last 24 hours (built, [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md) D2, D6, D7) | `ralphy-machine`, one native call per platform; the daemon of that machine, which reads it every 5 s and keeps the history | the `meter` level of the `machine` socket channel (a peer's forwarded by the page's daemon): the header meter, the host row of the Containers view; the memory signal of ADR-0083 (planned) | a sum of container loads; the `sysinfo` crate; a process spawned to read it; a reader in the page | 1, 2, 3 (the history is sent when the subscription opens) |
| Disks, network, GPU, top consumers and listening ports of a machine (planned, [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md) D3–D5, D8, D15, D16) | `ralphy-machine`, and the shared process reader of `ralphy-proc-util`; "Belongs to" from the **process registry** (console) and the cgroup (engine container) | the `detail` level of the `machine` socket channel, while the load summary, the Resources tab or its detached window is open | a command line or environment of a process; a parent-PID walk for the console; a spawned `netstat`, `ss`, `lsof` or `nvidia-smi`; another daemon's reading | 1 (each 1, 5 or 10 s for what is on screen), 2, 3 |
| The memory state of a machine (normal, low, short), and a nearly full disk (planned, [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md) D9, D12) | the daemon of that machine: `ralphy-machine` reads, the daemon keeps the state | an attention request (ADR-0085); the memory trigger of ADR-0083 (planned) | a second definition of "memory is short"; a threshold kept in the page; a CPU reading | 1 |
| OpenCode program and its version (planned, [ADR-0094](./adr/0094-opencode-1-and-2.md)) | `ralphy-proc-util::opencode` | the locator and the version reader; the doctor; the roster row's version field | the folder of the binary; a second parse of `opencode --version` | when the roster is read; again when the binary's modified time changes |

## 8. Fitness functions

A fitness function is a check that fails when the architecture breaks, for
any code, including code that does not exist yet. A behaviour test is not one.

**In place:**

| Rule | Check |
| --- | --- |
| The daemon links no vendor crate | `daemon_manifest_has_no_vendor_dependency` |
| No `tokio`/`reqwest` in the CLI | `cli_manifest_pins_ureq_excludes_reqwest_tokio` |
| Event vocabulary pinned | `every_decoder_arm_has_a_pin` |
| No source file has more than 500 lines, every line counted (Rust, TypeScript, HTML and `.mjs`) | `cargo run -p xtask -- oversized --check`, which the `oversized` CI job runs on every push (ADR-0022 §9) |
| No line of Rust or TypeScript is wider than 100 characters (comments and strings included) | the same command and CI job (ADR-0022 §9) |
| No production function scores over a complexity of 10 (cognitive complexity read from the source text in Rust, oxlint `complexity` with `variant: "modified"` in TypeScript); an exception is a marked line, and their number may only go down | `cargo run -p xtask -- complexity --check` in the `complexity` CI job for Rust, the `.oxlintrc.json` rule in the `ui-tests` job for TypeScript, and the ratchet `complexity_exceptions_do_not_grow` (ADR-0081) |
| Text a user reads cites no ADR | `crates/xtask/tests/user_text_cites_no_adr.rs`, `no_help_text_cites_an_adr` |
| UI written voice | `cargo run -p xtask -- ui-copy --check` (ADR-0065) |
| Changelog fragments parse | `cargo run -p xtask -- changelog --check` (ADR-0056) |
| UI asset contract | `node --test crates/ralphy-daemon/ui-tests`, oxlint (ADR-0057) |
| Every `/api/…` or `/ws/…` path cited in the code, the tests, the browser checks and the docs of the product as it is names a route a router serves; the ADRs, plans and dated docs are not read | `every_cited_route_is_served` (`crates/xtask/tests/ui_contract/`), with `NOT_SERVED` for a citation that is not served on purpose |
| ADE modules type-check, and no first-party classic script comes back | `tsc --noEmit -p crates/ralphy-daemon/assets/ui`; `first_party_scripts_move_to_typescript_and_never_back` (`crates/ralphy-daemon/src/tests/`), with `CLASSIC_SCRIPTS` empty and `MODULE_WINDOW_NAMES` as ratchets (ADR-0075) |
| No explicit `any` in any ADE module, with no exception | oxlint `typescript/no-explicit-any` (`.oxlintrc.json`, no override); `explicit_any_matches_the_baseline` (`crates/xtask/tests/ratchets/`), with an empty `ANY_BASELINE`; and `no_escape_hatch_in_the_workbench` for `as unknown as` and `@ts-` directives (ADR-0075 D6, #613) |
| A cast written over another cast (`x as A as B`) does not spread in the ADE | `no_escape_hatch_in_the_workbench` (`crates/xtask/tests/ratchets/`), with `CHAINED_CAST_BASELINE` as an exact ratchet by module (#653) |
| The pins on console text read the whole console family | `the_console_family_lists_every_module_on_disk`, which keeps `CONSOLE_FAMILY` in `crates/ralphy-daemon/src/tests/` equal to the family modules on disk (ADR-0073, the 2026-10-11 amendment) |
| The pins on shell text read the whole shell family | `the_shell_family_lists_every_module_on_disk`, which keeps `SHELL_FAMILY` in `crates/ralphy-daemon/src/tests/` equal to `app.ts` and the modules `main.ts` registers with Alpine (ADR-0073, the amendment of 2026-10-11 on the shell) |
| The cards, the operator messages and the column paint keep their owners | `the_notes_reach_the_console_as_measured` (`NOTES_CONSOLE_REACH`), `shell_flash_reach_matches_the_baseline` (`SHELL_FLASH_REACH`) and `the_column_paint_has_one_owner` (`crates/xtask/tests/ratchets/`), read through the `ui-copy` lexer (ADR-0073, the 2026-10-10 amendment) |
| The `WBConsole` and `WBNotes` member lists change only by a design decision | `crates/ralphy-daemon/ui-tests/wb-api-members.test.mjs` (ADR-0073, the 2026-10-10 amendment) |
| The page opens a WebSocket in one place only, `persistentSocket` in `wb-daemon.ts` | `websocket_sites_match_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on the `new WebSocket(` sites in the ADE modules (ADR-0082 D1) |
| UI settings mirror matches the Rust keys | the `WB_SETTINGS` test in `crates/ralphy-daemon/src/tests/` |
| Core names no vendor crate; no adapter depends on another; the daemon links neither core nor a vendor crate; `ralphy-pricing` and `ralphy-release` are leaf crates | `core_and_adapters_keep_their_dependency_edges` (`crates/xtask/tests/crate_dependencies.rs`) |
| `git`, `gh` and `ssh` are spawned only by their owners (§6) | `spawn_sites_match_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on literal `Command::new("git" \| "gh" \| "ssh")` sites |
| Only `ralphy-containers` depends on `bollard` | `only_the_containers_crate_depends_on_bollard` (`crates/xtask/tests/crate_dependencies.rs`), over the full `cargo metadata` graph (ADR-0105 D1) |
| `docker`, `podman` and `wslc` are named as programs only in `ralphy-containers` | `engine_programs_are_named_by_the_containers_crate_only` (`crates/xtask/tests/ratchets/`), on the string literals of production code, with three named exceptions that reach no engine (ADR-0105 D4) |
| `ralphy-git-read` runs only read-only git commands | `every_read_is_on_the_read_only_list` (`crates/ralphy-git-read/src/lib.rs`), ADR-0069 D2 |
| The forge does not spread | `forge_use_matches_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on the `github::` items used in `ralphy-cli` and on `gh issue view` in `assets/prompts/` |
| A new ADR has a closed-set status and kind and, if structural, a Compliance section | `new_adrs_have_a_closed_status_and_kind` (`crates/xtask/tests/adr_map.rs`), from ADR-0068 on |
| This file stays true | `the_architecture_map_cites_real_adrs_and_every_structural_one` (`crates/xtask/tests/adr_map.rs`): every ADR cited here exists, and every structural ADR from ADR-0068 on is cited |
| The browser and the daemon agree on each reply | shared replies in `crates/ralphy-daemon/ui-tests/fixtures/`, written by the Rust tests (`tests/support/golden.rs`) and read by `ui-tests/shared-replies.test.mjs`; `message_types_without_a_shared_reply_match_the_baseline` (`crates/xtask/tests/ui_contract/`), a ratchet on message types without one (ADR-0070) |
| The ADE markup holds no HTML comment, a part marker alone on its line aside | `workbench_markup_has_no_comments` (`crates/xtask/tests/ratchets/`), with no baseline: it walks each `.html` file under `assets/ui/` and lists `file:line` (ADR-0073 amendment, #941) |
| An Alpine attribute of the ADE markup holds one member read or one call with plain arguments | `attribute_logic_matches_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on the compound sites of each `.html` file under `assets/ui/` (`COUNTED_SITES`, empty: the target of 0 sites is reached; a new compound site fails) (ADR-0073 amendment, #942) |
| A run status or outcome has one wording, in `assets/wording/run.json`: no surface writes its icon or fallback by hand | `value_wordings_have_one_source` (`crates/xtask/tests/ratchets/`), a ratchet on those literals in the terminal, Telegram and ADE sources, with its counted sites listed and a target of 0 statuses (ADR-0078) |
| The catalog and the code agree on each run value, both ways | `issue_status_matches_the_catalog` and `run_outcome_matches_the_catalog` (`crates/ralphy-cli/src/wording/tests.rs`): every value has an entry and every entry has a value |
| The catalog and the code agree on each failure, both ways | `working_tree_failures_match_the_catalog` (`crates/ralphy-core/src/wording.rs`) and `daemon_failures_match_the_catalog` (`crates/ralphy-daemon/src/wording.rs`): every failure code has an entry and every entry has a code |
| The ADE `CAUSE` table only shrinks as failures move into the catalog | `failure_cause_rows_match_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on its rows in `wb-fail.ts` (#685) |
| A collected verb that answers with CLI text only moves to a failure reply | `failure_cli_text_verbs_match_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on the Query and Mutate verbs of `effect_class` that are not in `MOVED_VERBS` (#685) |
| A daemon reply carries a failure, not free error text | `failure_free_text_matches_the_baseline` (`crates/xtask/tests/ratchets/`), a ratchet on the sites of `ralphy-daemon` that write free text; its doc lists each pattern (#685) |
| A catalog text follows the written voice | `cargo run -p xtask -- ui-copy --check`, which reads the catalog values as `wording:value` (ADR-0065, ADR-0078) |
| Every error text the UI compares is one the Rust code produces | `every_error_literal_the_ui_compares_is_produced_by_rust` (`crates/xtask/tests/ui_contract/`, ADR-0070) |
| A limit repeated in the UI equals its Rust constant | `every_mirrored_limit_equals_its_rust_constant` (`crates/xtask/tests/ui_contract/`, ADR-0070) |

A **ratchet** records today's count of known violations and fails when the
count changes. It does not force fixing everything at once. When a count goes
down, the same change lowers the baseline, so the count cannot grow back.

The diagnosis behind this map, with the evidence and the full list of gaps,
is [architecture-diagnosis-2026-09-30.md](./architecture-diagnosis-2026-09-30.md).

## 9. Trust boundaries

Each row is a place where data or control enters from a less trusted zone
([ADR-0072](./adr/0072-the-security-model.md)). A new path across a zone
needs a row here before it has code. "Control" names the code that holds the
boundary.

| Boundary | What crosses | Control | Decided by |
| --- | --- | --- | --- |
| Network client → daemon | HTTP and WebSocket requests | The auth guard (`ralphy-daemon/src/routes/guard.rs`): Host and Origin, then the policy, then the session | ADR-0032 |
| ADE → audit log | **Device facts** the page reports about itself | A fixed shape with a size cap (`routes/api_audit.rs`); facts are recorded with source `client` and no access decision reads them | ADR-0074 |
| ADE → scroll probe file (developer build only) | **Scroll probe** records the page reports about its own scrolls | A fixed shape of numbers and closed values (`probe.rs`); served only in a build with the `scroll-probe` feature; no access decision reads a record | ADR-0084 |
| ADE → repo | Verbs from the browser | The verb registry and argv shape checks (`dispatch.rs`, `dispatch/argv.rs`); path confinement (`confine.rs`, `fswrite.rs`) | ADR-0036 |
| HTML document with its scripts allowed → daemon | Reads of the document's own files, and what a script in a frame can send | A token per tab as the only key of `GET /preview/…` (`preview.rs`), made by the daemon the browser talks to, which reads a peer project's files through `/api/peer/preview`; a policy on every answer that gives the document an opaque origin and lets it load only its files; the guard refuses a frame that navigates to `/api` or `/ws` (`routes/guard.rs`) | ADR-0089 |
| Local web application in a frame → daemon (planned) | The pages, scripts and requests of an application on a loopback port the operator named | A token per frame as the only key of `/app/…`; the daemon builds each request to the application and keeps its cookies; a policy on every answer that gives the document an opaque origin and keeps its requests inside the route | ADR-0090 |
| Peer daemon → daemon | Verbs and sessions from a peer, over channels of its page socket `/ws` | The peer's bearer token, dialled on loopback or through `ssh -L` only | ADR-0052, ADR-0067 |
| **Neighbor** daemon → daemon | The name, avatar and port a neighbor answers on `GET /api/neighbor`, with no login; the login page reads the list from `GET /api/neighbors` | A fixed shape of three fields, read on `127.0.0.1` in the port range only; shown only on the login page, as links; no access decision reads it | ADR-0032 (amendment of 2026-11-30) |
| Browser with a **setup code** → daemon (planned) | The setup code, once, then the **first-run setup** steps | The normal policy of the bind first; then the code, compared in constant time by `ralphy-daemon/src/setup.rs` (built) with a limit on wrong attempts, traded for a setup cookie that carries the daemon id and the session epoch; the code is read only from the URL fragment by the page | [ADR-0102](./adr/0102-the-first-start-names-the-daemon-and-the-ade-finishes-the-setup.md) |
| Agent in a squad → daemon (planned) | Squad chat and squad tool calls over MCP | A console token per agent console, scoped to its fence, required on loopback too | ADR-0076 |
| Forge → prompt | Issue body, comments, attachments | The label gate; the comment trust filter (`ralphy-core/src/github/comments.rs`); the charters | ADR-0032 (H), ADR-0072 D5 |
| Agent → repo and forge | Tool calls of the vendor CLI | The guard hook (`ralphy-cli/src/guard.rs`) or the vendor's deny policy; the push block in git's settings (`ralphy-core/src/git/push_block.rs`); the verify gate | ADR-0072 D6, ADR-0011, the adapter's ADR |
| Ralphy → child process | Environment and argv | The environment scrub of each spawn site | ADR-0072 D7 |
| Ralphy in WSL (the daemon and the CLI) → the Ralphy binary for Windows | The **store key** to protect or open, on stdin and stdout; the path of the binary, read from a file of the Windows store | `ralphy-daemon/src/sealed/mechanism/windows_binary.rs`: the path only from the file `peers/windows-binary` that the Windows daemon writes, never from a `PATH`, and only a path on a Windows drive with no `.` or `..` part; the access list of the Windows profile guards that file, and the WSL side checks no owner, so the first `--peer-store` must be the operator's own store; the store in WSL keeps the folder of that file in `windows-binary-folder`; a versioned protocol (`protocol.rs`), with a size cap on both sides; a time limit and an output cap; an answer counts only when the program ends well; a question to open that gets no answer goes through another interop socket of WSL, only one that root made and a live process holds (`windows_binary/interop.rs`); the command `seal-bytes` does nothing but protect and open, before Ralphy reads a setting or a store | [ADR-0109](./adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md) D4 |
| `ssh` → the child `ralphy` → the process that started `ssh` (askpass) | A prompt, then the account password or the passphrase of the **peer key** | A loopback socket; each request names a one-time nonce with a kind, a count of answers and a deadline; each kind answers an exact list of prompts; the child never opens the store | ADR-0067 (amendment of 2026-09-30), [ADR-0110](./adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md) D4 |
| Outside service → Ralphy | Releases, prices, vendor answers | The owner in §6: HTTPS, timeout, size cap, shape check | ADR-0068, ADR-0072 D9 |
| Container engine → daemon and ADE (built) | Lists, inspect documents, image histories, logs, events and labels of an engine on the daemon's own machine | Only `unix://` sockets, pipes of this machine (`npipe:////./pipe/`) and the engine tunnel, a child process on the same machine; the caps and shape checks of `ralphy-containers`; secrets removed by the host daemon before it answers; a path from a label used only when `confine.rs` confines it to a registered project; text shown through `wb-html.ts` | [ADR-0105](./adr/0105-the-ade-shows-the-containers-of-each-host.md) |
| Other local users → daemon and ADE (planned) | Names, executable paths and socket records of processes the operator does not own, read from the operating system | Only native reads with no privilege and a time limit; no command line or environment is read; text shown through `wb-html.ts`, never as markup; the `machine` channel refused to a console token and to MCP tools | [ADR-0107](./adr/0107-each-daemon-reads-its-own-machine.md) D5, D10, D13 |
| Release → operator's machine | A new binary | SHA-256 check before replace; from the ADE, an operator session only | ADR-0056 |
| Upstream → ADE assets | Vendored browser libraries | CODEOWNERS review, `xtask capabilities`, a recorded version and hash | ADR-0057, ADR-0072 D12 |
