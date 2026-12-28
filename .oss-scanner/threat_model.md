# Threat model

This file is for a security scanner or a security reviewer. It says what
Ralphy is, where untrusted input enters, and how to rate a finding. The full
model is in [ADR-0072](../docs/adr/0072-the-security-model.md), and the table
of boundaries is in [ARCHITECTURE.md](../docs/ARCHITECTURE.md), section 9.
When this file and one of those disagree, those are correct.

## What this project does

Ralphy is a developer tool for one operator. It has three parts:

- **The runner** (`ralphy run`) takes GitHub issues that carry a queue label,
  gives each one to a coding agent, runs the checks itself, and commits.
- **The daemon** (`ralphy daemon`) is an HTTP and WebSocket server, on
  `127.0.0.1:7257` by default. It serves the ADE, a browser page that opens
  terminals, edits files, and drives agents.
- **The CLI** (`ralphy`) connects the parts.

By design, a logged-in page is a shell as the operator. Also by design, an
agent runs as the operator, with no sandbox. So the important question is not
what the operator can do. It is **who else can act as the operator**.

## Who is trusted

| Actor | Trust |
| --- | --- |
| The operator | Full |
| Another process on the operator's machine | Full by default; none with `require-login` or `require-token` |
| A web page in the operator's browser, on any other origin | None, always. Another port of the same host name is another origin |
| A network client of the daemon | None until it logs in or sends the daemon token |
| A peer daemon | As much as the local daemon. The vault verbs that only an operator may use need a relay grant |
| The body of an issue with the queue label | Trusted |
| An issue comment | Untrusted, unless the author is an owner, member or collaborator |
| A file in a repository | Untrusted when the ADE shows it |
| The output of an agent, a terminal or a container | Untrusted when the ADE shows it |
| An answer from GitHub, a vendor, Telegram or a storage provider | Untrusted data |

## Where untrusted input enters

- **Requests to the daemon.** The guard is
  `crates/ralphy-daemon/src/routes/guard.rs`. It checks Host and Origin on
  every request, before the login policy.
- **The paths with no login.** They are the static page, `/api/login`,
  `/api/session`, `/api/neighbor`, `/api/neighbors`, the setup code
  (`routes/guard/setup_gate.rs`), and `/preview/{token}/...`, whose token is
  its only key.
- **The WebSocket `/ws`.** One socket carries many channels: `mux/`,
  `routes/ws_command/`, `routes/ws_session/`, `routes/ws_tree/`.
- **Verbs and their arguments.** `dispatch/verb.rs` and `dispatch/argv.rs`.
- **Paths from the browser.** `confine.rs`, `fswrite.rs`, `uploads.rs`,
  `tree.rs`, `preview.rs`.
- **Peer daemons.** `peer/` and `routes/api_peer.rs`.
- **Issue comments and attachments.** `crates/ralphy-core/src/github/`.
- **Text that the page draws**: markdown, HTML files, diagrams, terminal
  output, container names and logs. The files are in
  `crates/ralphy-daemon/assets/ui/`.

## Components that matter most

1. The guard, the login, the session cookie, the setup code and the step-up:
   `routes/guard.rs`, `auth/`, `cookie.rs`, `totp.rs`, `password.rs`,
   `setup.rs`.
2. Path confinement and file writes, on Windows rules too: letter case, a dot
   or a space at the end of a name, 8.3 names, alternate data streams,
   junctions.
3. Verb dispatch and the arguments of each child process.
4. The peer routes, the ssh tunnel and the relay grant.
5. The secrets: `sealed/`, `vault/`, `owner_only.rs`, `child_env.rs`.
6. The HTML that the page draws, and the frames that show a document.
7. The updater: `crates/ralphy-cli/src/update/`.

## Components that matter least

- `crates/xtask` and `scripts/` run only on a developer's machine.
- `crates/ralphy-daemon/assets/ui/vendor/` holds libraries of other projects.
  Report a flaw there to that project. How Ralphy calls the library is in
  scope.
- Test code, `*_test_child.rs` and `tests/fixtures/`.

## How to exercise it

The daemon keeps its files in a store. Always give it an empty one:

```sh
export RALPHY_DAEMON_DIR="$(mktemp -d)"
cargo run --locked -p ralphy-cli -- daemon --port 7300
cargo nextest run --locked -p ralphy-daemon
```

- `crates/ralphy-daemon/src/tests/` calls the router with no network.
- `tests/browser/security/` holds the security checks in a real browser.
- A test that calls a real vendor CLI, GitHub or `ssh` needs the network, so
  it does not run in an offline scan.

Ralphy ships on Windows, Linux and macOS. A scan on Linux does not compile the
code under `cfg(windows)` or `cfg(target_os = "macos")`. Read that code, and
say in the report that it was not run.

## How to rate severity

Name the attacker and the bind policy that the attack needs.

- **Critical**: a web page on another origin, or a network client that is not
  logged in, runs a command, opens a console, or gets a credential.
- **High**:
  - a login, a step-up or a setup code can be skipped;
  - a script from a file, a terminal, a container or an issue runs in the
    origin of the daemon;
  - an issue comment from an outsider reaches a prompt of a run as trusted
    text;
  - a caller that has only a preview token gets anything other than files of
    that one document's project.
- **Medium**:
  - a write outside a registered project, or into `.git`, through a file verb;
  - a secret of Ralphy in a log, an event, an error, the page, or the
    environment of a child process;
  - a peer that uses the vault with no relay grant.
- **Medium** also: text from an issue or a file changes how the page looks
  outside its own box, or adds a form or a button to it.
- **Low**: a leak of data that is not secret, or a crash that a local caller
  causes in one request.

If the caller can already open a console under the same policy, lower the
severity by one level. The attack gives that caller nothing new.

## Accepted risks: do not report these

- Another user or process on the same machine reaches the daemon while
  `require-login` is off. `SECURITY.md` tells the operator what to turn on.
- A logged-in operator, or an agent, runs any command. The guard hook reduces
  mistakes, and it is not a sandbox.
- An agent can write to GitHub through `gh api`.
- A prompt injection that needs the model to obey text that is already marked
  as data.
- The daemon does no TLS. On a shared host, login over plain HTTP on the local
  network is a declared risk, and the login page says so.
- The checksum of a release comes from the same release as the archive.
- `'unsafe-eval'` in the content security policy. Alpine and Monaco need it.
- Denial of service by a flood of requests. A single small request that stops
  the daemon is in scope.
- A logged-in operator uploads a file over `.ralphy/settings.json`.
- `GET /api/session` says whether a password is set.
- A setting whose name ends in `_i_understand_the_risk`, once it is on.

ADR-0072 has the reason for each one.
