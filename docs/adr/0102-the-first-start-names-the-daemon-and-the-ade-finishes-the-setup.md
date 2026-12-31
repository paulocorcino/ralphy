# The first start names the daemon, and the ADE finishes the setup

Status: proposed
Kind: structural
Protects: operability, security

Amended by ADR-0032 (amendment of 2026-12-26: D4, the setup link of a daemon with a public name is `https://<name>/#setup=<code>`).

## Context

The documented first use is three commands: `ralphy daemon setup`, `ralphy
daemon add .`, `ralphy daemon` (docs/install.md §3). `daemon setup` asks four
things in the console: a name, an avatar, an authenticator app (TOTP) and a
password. The last two already accept a blank line to skip
(`crates/ralphy-cli/src/daemon/setup.rs`), and setup never turns on
`require-login`.

The console step is not required by the code. On a loopback bind the daemon
starts with no identity: it logs a hint (`crates/ralphy-daemon/src/serve.rs`,
`load_identity`), `GET /api/identity` answers 404, the ADE shows a robot with
no name, and `--peer-store` is ignored. The browser already enrolls TOTP, sets
the password and remints the token from the Security panel
(`crates/ralphy-daemon/src/routes/api_security.rs`). It cannot set the name or
the avatar, and it does not lead a new user to a project and an agent.

The identity is read once at boot (`serve.rs`, `let id = load_identity()`)
and given to the router, so a name set from the browser needs the daemon to
read the identity again while it runs.

Two rules limit any setup done in a browser. A network bind with no credential
does not start (ADR-0072 D2). On a **shared host** the login is required and
the daemon does not start until a TOTP seed is armed (ADR-0032, amendment of
2026-11-30, S4). That amendment is not built yet. In both cases, setup done
in a browser by whoever opens the page first would let a neighbor, or a
stranger on the network, choose the operator's factors.

## Decision

**D1. The first start names the daemon.** A daemon whose store has no
identity at boot creates one with `identity::baptize`: the name from
`identity::suggest_name(hostname)`, an avatar picked at random from
`identity::AVATARS`. After the first start a daemon always has a name.

*Amended 2026-12-17:* a daemon name has at most 32 characters, and a hyphen
only between two letters or digits: not at an end, and not two in a row.
`identity::validate_name` refuses any other new name; a name saved before
this rule keeps working, because a load does not validate it. The name from
the host, and `default_name` with its `-2` suffix, are cut to fit. Step 1
shows the rule and checks it while the operator types; the daemon stays the
authority and also refuses a reserved word.

**D2. The first start marks the setup as pending.** The same start writes
the setup state to the daemon store: pending, and the steps done or skipped.
A store that had an identity before this ADR counts as done, and its owner
never sees the setup page. The setup state has one owner: the daemon store.
No browser keeps its own copy.

**D3. A pending setup has a setup code.** While the setup is pending, each
start writes a new random code of at least 128 bits to a file in the store
that only the owner account can read (mode 0600; on Windows an ACL for the
user only). The code ends when the setup is done, and the file is deleted.
The setup code is a secret Ralphy owns (ADR-0072 D7).

**D4. The code travels in the URL fragment only.** The setup link is
`http://<address>/#setup=<code>`. The CLI commands that start or describe the
daemon print it while the setup is pending: `ralphy daemon` in the
foreground, `ralphy daemon install`, and `ralphy daemon status`. `daemon
install` and the tray (ADR-0097) open it in the browser. The daemon log never
holds the code, and no query string, request path or command line ever holds
it: to open the link, they write a page that only the owner account can read
(mode 0600, or an owner-only ACL) that moves the browser to the link, and
pass the browser the path of that page.

**D5. The page trades the code for a setup cookie.** The page reads the
fragment, removes it from the address bar and the history, and posts the
code once. The daemon compares it in constant time, limits wrong attempts as
it limits logins, and answers with a setup cookie that carries the daemon id
and the session epoch. The setup routes accept only that cookie. The normal
bind policy still applies first. Except on the shared-host gate (amendment
below), the code adds a check, it never replaces one.

*Amended 2026-12-12:* while the shared-host setup gate (D6) holds, the code
page, `GET /api/session`, `POST /api/setup/code` and the routes the setup
cookie opens skip the bind policy: there the setup code is the credential.

**D6. Without the code, a single-user daemon works as today.** On a host that
is not shared, a page with no setup cookie gets the full ADE (ADR-0072 D1)
and a bar that says the setup is not finished and how to get the link
(`ralphy daemon status`). On a shared host the daemon starts and, until the
setup arms a TOTP seed, serves only the page that asks for the setup code and
the setup routes.

*Amended 2026-12-17:* a page that the bind policy admits gets the setup
cookie with no code, from `POST /api/setup/open`, and the page opens the
setup on its own when the setup is pending. Such a page already has the
whole ADE: it can set the factors in the Security panel and end the setup
with `POST /api/setup/dismiss`, so the code added nothing for it, and a
start that does not open the link (a daemon started in the background)
left the operator with only the bar. On the setup gate the bind policy is
skipped, so `POST /api/setup/open` is refused there and only the code
opens the setup. The bar stays for that case.

*Amended 2026-12-29:* the setup gate also answers `GET /api/about` to a request
with the access token. An update knows by that answer that the new daemon works
(ADR-0056 §13), also on a host whose setup did not end.

*Amended 2026-12-31:* the setup gate serves every request that has the access
token, except the setup routes (`/api/setup` and below) and the requests that
change the login (`/api/security/`, all but `GET`). With no authenticator set,
those changes ask for no fresh code, so the token could turn the login off.
`ralphy host add`
reads that token over SSH, from a file that only the operator's account can
read, so a peer has already proved who it is. Before this, a host with two
person accounts refused the daemon that added it until somebody set an
authenticator there. The setup is for a person who opens this daemon in a
browser: without the token, the gate stays as it was. The token opens nothing
more than it opens after the setup.

**D7. The setup has four steps.** A step indicator, Back, Skip and Continue
are on every step.

1. Name and avatar, filled from D1. The operator accepts or changes them.
2. Security: an authenticator app and a password. Each can be skipped, and
   the step says in one sentence what a skip leaves open. A "Require login"
   box is off by default. On a shared host this step cannot be skipped and
   `require-login` is on and cannot be turned off here.
3. Add a project, with the Add project dialog that exists. Skipped when the
   daemon already has a project.
4. Open the first agent. The step reads the agent list from the **doctor**.
   With no agent CLI found, it shows the doctor result: what to install and
   how to sign in. The step can be skipped.

The setup ends in the ADE, with the project and the console open.

*Amended 2026-12-17:* step 2 is one choice, "Who can open Ralphy?", because
the three parts of the first form read as three protections and they are
one. The login always asks for the authenticator code; a password is only
asked after the code, so a password alone protects nothing. "No login" is
the choice that skips the step. "Log in with a code from your phone" needs
the authenticator app, offers the password as an option, and turns
`require-login` on when the setup ends. On a shared host only the second
choice is shown. The Security dialog shows the same model: a Login card
with the two choices and the two factors, then the access key, then the
content from other websites.

**D8. The setup page never shows the access token.** A loopback bind does
not use it, peers get it without the operator, and the Security panel
remints it.

**D9. A rename applies without a restart.** The router, presence, the peer
announcement and `GET /api/identity` read the current identity, not the one
read at boot. A rename keeps the daemon id (ADR-0032 §8).

**D10. A skipped step stays one click away.** Until the setup is done, the
account menu has a "Finish setup" item that opens the page at the first step
not done. When every step is done or the operator dismisses the item, the
setup is done. After that the Security panel stays the place for the factors.

**D11. `ralphy daemon setup` stays, for a machine with no browser.** The
interactive form ends a pending setup and deletes the code. The form with
`--name` and `--avatar` only renames and does not change the setup state.

**D12. Setup progress never leaves the machine.** No step reports to any
service. The audit log records the start and the end of the setup, like
every other change of state (ADR-0074).

## Consequences

- This amends ADR-0032 §8: the name is given at the first start, suggested
  from the host name, and the operator changes it in the ADE or with `daemon
  setup`. It amends S4 of the 2026-11-30 amendment of ADR-0032: on a shared
  host the daemon starts, and the setup page arms the TOTP seed. S4 is not
  built yet, so its build follows this ADR.
- This amends ADR-0072 D7: the setup code joins the list of secrets Ralphy
  owns.
- The host check "the daemon has no name" (`crates/ralphy-cli/src/host/checks.rs`)
  becomes rare: a remote daemon names itself at its first start.
- docs/install.md §3 drops `ralphy daemon setup` from the first commands.
  docs/daemon.md keeps it as the path with no browser.
- The setup page is a new full-page view in the ADE. Its step indicator gets
  an entry in docs/DESIGN-SYSTEM.md before code.
- docs/ARCHITECTURE.md §7 gets two facts: the setup state and the setup code,
  both owned by the daemon store.
- On a shared host the setup code crosses plain HTTP when the browser is on
  another computer, like the password does. ADR-0032 S6 already declares
  that risk; the code lives only until the setup ends.

## Considered options

- **The first page to open does the setup, with no code.** On a shared host
  or a network bind, a neighbor or a stranger could choose the factors before
  the operator. Rejected. The amendment of 2026-12-17 to D6 opens the setup
  with no code only for a page the bind policy admits, which never covers
  the setup gate.
- **A setup code only on a shared host.** Two paths to build and test, for
  no gain: the CLI and the tray open the link, so the operator types nothing
  either way.
- **The name stays empty until the operator chooses one.** Peers, presence
  and `host add` would keep a manual step that the hostname already answers.
- **The setup state in each browser.** Every new device, a phone for
  example, would show the setup again.
- **A dialog over the ADE.** Steps 3 and 4 need the ADE behind them, and a
  dialog over an empty ADE hides what the steps point at.
- **Show the access token once, as the CLI does.** It puts a secret on the
  screen that a loopback operator never uses.

## Compliance

- D1: not checked by code yet: the build adds a test that a first start on
  an empty store writes an identity with a valid name.
- D2: not checked by code yet: the build adds a test that a store with an
  identity and no setup state reads as done.
- D3: not checked by code yet: the build adds a test of the file mode on
  Unix and of the ACL on Windows, and a test that done deletes the file.
- D4: not checked by code yet: the build adds a test that the daemon log
  never contains the code, and that no route reads it from a query string.
- D5: not checked by code yet: the build adds a test that a setup route
  refuses a request with no setup cookie, on every bind policy.
- D6: `crates/ralphy-daemon/tests/setup_gate.rs`.
- D7, D8, D10: not checked by code: UI behavior, checked in the browser
  (docs/TESTING.md).
- D9: not checked by code yet: the build adds a test that a rename changes
  `GET /api/identity` with no restart.
- D11: not checked by code yet: the build adds a test that the interactive
  setup ends a pending setup.
- D12: not checked by code: manual, reviewed in the PR.
