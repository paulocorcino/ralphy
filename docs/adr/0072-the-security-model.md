# The security model: trust zones, and the premises every change keeps

Status: accepted
Kind: structural
Protects: security, integrity of change

Amended by ADR-0114 (proposed: D6, an unattended Grok Build session proves its
guard with a prompt that the hook blocks).

Amended 2026-10-14: D12, the install scripts (ADR-0056 §12).

Amended 2026-10-28: D6, a guard that cannot start fails open; an unattended session waits for its first hook event before its work.

Amended by ADR-0103 (accepted: cloud storage; the storage provider's refresh token under D7, an opt-in as consent to send under D8, the provider as a configured service under D9).

Amended by ADR-0076 (proposed: a new trust zone, an agent in a squad, and a console token given to the agent by design as an exception to D7).

Amended by ADR-0083 (proposed: the daemon acts only on processes in its custody record; the undocumented call of D13 that suspends a console is withdrawn, 2026-12-20).
Amended by ADR-0088 (proposed: D13, the undocumented call is the job freeze, and the daemon acts only on a container it made).

Amended 2026-11-07: D7, the page may send the Telegram token, write-only.

Amended by ADR-0089 (D10: an HTML file runs its scripts when the operator allows it, from a route with a token; a frame cannot navigate to a data endpoint).

Amended by ADR-0109 (proposed): D7, the secrets of the store are sealed to this OS account on this host, not only owner-only.

Amended by ADR-0093 (proposed: D6, a setting lets the agent of a console push and write pull requests; the operator edits it in the ADE, an exception to D1).

Amended by ADR-0102 (proposed: D7, the setup code of a pending first-run setup is a secret Ralphy owns).

Amended 2026-12-05: D12, a dated exception to the single-version rule for the MCP SDK (ADR-0076 D6).

Amended 2026-12-06: D7, the shell environment the daemon gives its children never carries Ralphy's secrets (ADR-0032 amendment of 2026-12-06).

Amended 2026-12-10: D12, a dated exception to the single-version rule for the `age` library of the vault (ADR-0092).

Amended 2026-12-10: the trust zone of a peer daemon: it reaches the vault verbs of the operator only with a relay grant (ADR-0092 D10a).

Amended 2026-12-31: D1, a changed `events.url` never takes the saved token with it (ADR-0019 §10).

Amended 2027-01-02: D6, git settings in the environment stop the push of an unattended agent, whatever text starts it.

## Context

Ralphy runs AI agents with shell access on the operator's machine, serves an
ADE that opens shells in a browser, and installs its own updates. Each
of these is a way into the machine, and each was secured when it was built:

- ADR-0032 and its amendments: the daemon's bind, login, session, TOTP,
  step-up, response headers, comment trust, local-only keys.
- ADR-0036: the closed verb registry and path confinement.
- ADR-0049, ADR-0055, ADR-0064: what the daemon may serve and write.
- ADR-0052, ADR-0067: peers and the ssh tunnel.
- ADR-0056: the release watch and the update.
- ADR-0041, ADR-0042, ADR-0043: per-vendor guards and risk hatches.

No document states the whole model: who is trusted, where the boundaries
are, and which rule holds at each one. A change to one surface cannot see
what the others assume. `docs/ARCHITECTURE.md` §2 has the one general rule:
the strongest option is the recommended default, but it is opt-in, and
Ralphy never takes a capability away from the operator.

The audit of 2026-09-21 (two passes, findings F1–F16, code reading and a
live probe) covered the daemon in depth. Its fixes and its accepted risks
are in the ADR-0032 amendment of that date. An inventory on 2026-10-01
(code reading only) covered the two surfaces the audit did not reach in
depth: the agent session and the distribution chain. The gaps it found are
listed under Compliance, next to the premise each one breaks. The largest:

- Claude's plan session and its triage, consolidate, diagnose and draft
  tasks run with the permission gate off and no guard hook
  (`crates/ralphy-agent-claude/src/settings.rs:214`, `tasks.rs:45`), while
  they read issue text. Only the execute session has the guard.
- The guard exits 0 (allow) when it cannot read its input
  (`crates/ralphy-cli/src/guard.rs:349-356`), and it does not deny
  `gh pr create`.
- `queue.trust_all_comments`, which undoes the comment trust filter, can be
  set from the ADE (`crates/ralphy-daemon/assets/ui/wb-settings.js:180`).
- The updater checks a SHA-256 that comes from the same release as the
  archive (`crates/ralphy-cli/src/update/apply.rs:128`). The binaries are not
  signed. D12 accepts this, with the reason.

## Decision

### Trust zones

| Zone | Trust | Why |
| --- | --- | --- |
| The operator | Full | Ralphy runs as the operator's OS account and acts for them. |
| Other processes on the operator's machine | Full under the default policy; none with `require-login` or `require-token` | A loopback bind trusts the local machine. This is correct only on a single-user host. |
| A network client of the daemon | None until it authenticates | It may be anyone who can reach the port or the tunnel. |
| A peer daemon | As much as the local daemon | It holds the peer's token and reaches it only through loopback or `ssh -L`. |
| The issue body | Trusted | The label is the gate, and only a user with triage rights can set it. |
| An issue comment | Untrusted, unless its author is an owner, member or collaborator | On a public repository anyone can comment. |
| The agent session | Acts as the operator; its output is unverified | A prompt can turn it. Its claims are checked by the runner, not believed. |
| An outside service (GitHub, models.dev, vendor APIs, Telegram, an event sink) | Its answer is untrusted data | Ralphy does not control it. |
| A Ralphy release | Trusted after its checksum is verified | It comes from this repository's release workflow. |
| The install script | Trusted as the `main` branch | The operator runs it before any binary exists, so nothing checks it. |

### Premises

**D1. The default is safe for one person on one machine, and the stronger
posture is one setting away.** The daemon binds loopback by default. A
setting that lowers the posture is allowed, because Ralphy never takes a
capability from the operator. A key that lets someone other than the
operator influence the agent, or sends data off the machine, is local-only:
the ADE shows it read-only, and `ralphy config set` changes it.
Local-only is not a boundary, because an ADE session can open a
console. It makes the change a deliberate gesture instead of one click. A
setting that lowers the posture costs a fresh factor when one is armed.
`queue.trust_all_comments` is local-only. `remote_control` is not: it opens
the run to the operator's own Claude account, which is inside the operator
zone. `events.url` is not: the token that goes with it is. A saved token
is never sent to another server than the one it was saved for (ADR-0019
§10), so a changed URL sends the data of the next runs to the new address,
but not the token. The docs tell
the operator when to use the stronger posture: `require-login` on any
machine that is not single-user, and a TLS front for any network reach.

**D2. A network bind fails closed.** A non-loopback bind with no credential
does not start. Host and Origin are checked on every request. The daemon
never terminates TLS: a front (a tunnel or a proxy) encrypts. A secret that
would cross a plain-HTTP hop that is not loopback is refused, or the
operator is warned; it is never sent in silence.

**D3. The browser reaches only the daemon, and only through closed
vocabularies.** A capability is a verb in the registry, not a new route. A
child process gets an argv, never a shell command line. Every argument from
the browser has its shape checked before it reaches a CLI, and a value that
git or `gh` would read as a positional comes after `--` or
`--end-of-options`.

**D4. The daemon writes only inside a registered root.** A path is confined
before any write. `.git` and `.ralphy` are refused under every spelling the
OS treats as equal, except a target that a verb itself fixes. Every read
has a size cap.

**D5. Forge text is input, never instruction.** The issue body carries
authority. In a run, a comment reaches a prompt, the blocked-by gate or a
handoff only if its author is an owner, member or collaborator. The charters
say that a comment is data about what its author wants.

Triage is the one exception, on purpose: it reads every comment and every
attachment, because the reporter of a bug is often an outsider and the
evidence is theirs. So Ralphy gives the triage session the thread itself,
with each outsider's comment marked, and the agent does not fetch the thread
on its own (ADR-0017 amendment of 2026-10-01, A1). An outsider's comment can
still shape a consolidated spec, which is then posted under the operator's
identity and trusted by the run. Interactive triage shows that spec before
it is published. Under `--yes`, ADR-0017 A2 holds such a spec back for the
operator.

**D6. The agent runs as the operator and is not sandboxed. Ralphy says so,
and puts a guard where the vendor allows one.** The flags that let an agent
run unattended (`--dangerously-skip-permissions` and each vendor's
equivalent) stay: an unattended run has nobody to answer a permission
prompt. The guard is a layer on top of them, not a replacement. Every
headless session runs with Ralphy's guard hook when the vendor offers a
pre-tool hook, and otherwise with the vendor's own deny policy. The
adapter's ADR names which one, or states that the vendor has neither. For
Claude, this means every headless session (plan, execute, triage, diagnose,
draft, consolidate) carries the guard's deny-list; the verification-cost
gate runs only in execute, because it reads the plan of the current issue.
The guard denies the forge writes the charter forbids: `git push`, every
`gh pr` verb that writes (`create`, `edit`, `ready`, `reopen`, `review`,
`comment`, `merge`, `close`), and `gh release`, `repo`, `workflow`,
`secret`, `auth`. It allows the `gh pr` reads (`view`, `list`, `diff`,
`checks`). It does not deny `gh api`: skills use it for legitimate reads and
writes, and a pattern wide enough to stop a hostile call would stop those
too. That is an accepted risk: an agent turned by a prompt can still write
to the forge through `gh api`. The guard fails closed: input it cannot read
(empty, or not JSON) is a deny with a message that says so, and a test pins
the payload shape Claude sends today.

**D6a. A security fix does not break what works.** A new deny rule, filter
or limit is checked against what the current flows do before it ships. A
rule that would block a command a charter tells the agent to run is a bug in
the rule.

**D7. A secret Ralphy owns stays with Ralphy.** The daemon token, peer
tokens, the events token, the Telegram token, the TOTP seed and the password
hash are stored owner-only on every platform: a secret file is created
owner-only (mode `0600` at creation on Linux and macOS, then renamed into
place; a protected DACL on Windows), not made owner-only after it is
written, and the store directory is owner-only too (`0700`). They are
removed from the environment of every child, and never appear in a log, an event, an error,
or the UI. They are compared in constant time. The operator's own forge and
vendor credentials do reach the agent, because the agent needs them; the
docs state this. The operator's shell environment reaches every console, agent session, run and verb child too, and
Ralphy's secrets are removed after it is merged (ADR-0032, amendment of
2026-12-06).

**D8. Ralphy never publishes on its own.** Ralphy pushes only when the
operator runs `ralphy sync push`. It never opens a pull request. An agent's
claim of success is not evidence: the verify gate runs the checks itself.

**D9. Every outside call has an owner and a limit.** The owner is the one
named in ARCHITECTURE.md §6. The call uses HTTPS, has a timeout and a cap
on the response size. It sends no identifier of the operator, except to a
service the operator configured to receive one (an event sink, Telegram).
The answer has its shape checked before it is used.

**D10. The ADE runs no script it did not ship.** The CSP allows no
inline script except by hash and allows no framing. Every HTML sink takes
DOMPurify output or static markup. First-party code has no `eval` and no
`new Function`. Remote content (images) is opt-in. `connect-src` names the
daemon's own WebSocket origins, not every host. Notes render through the
ProseMirror schema, which builds the DOM itself; their control is the
link-scheme allowlist, not DOMPurify. `'unsafe-eval'` stays in `script-src`
for Alpine and Monaco: removing it would mean the CSP build of Alpine and a
rewrite of its directives.

**D11. Every input the daemon accepts has an explicit cap.** This covers
request bodies, WebSocket messages, file sizes and item counts. A library
default is not a decision. The transport cap is derived from the largest
legitimate payload, not written as a free number: the base64 size of
`MAX_IMAGE_BYTES` plus 64 KiB. It applies to a frame of a channel of `/ws`
and the HTTP routes that carry a command, so a larger content cap raises
the transport cap with it. A general rate limit and per-request timeouts
are out of scope, by the non-goal on denial of service; the login throttle
stays.

**D12. The supply chain is pinned and watched.** Rust dependencies come
from crates.io only, and a RustSec advisory fails CI. Every action is pinned
by SHA, a workflow starts with `permissions: {}`, and a job gets a write
permission only when it needs one. Every vendored browser library has a
recorded version, source URL and SHA-256 in one manifest, a test recomputes
the hashes, and a daily scan checks those versions against the advisory
databases. A vendored library is updated by hand and reviewed, never by a
bot, because a bump can break the ADE. A release carries a SHA-256 per
archive and a build provenance attestation. The updater verifies the
archive's SHA-256 before it replaces the binary. That check detects a
corrupt or cut download; against an attacker it adds nothing to TLS,
because whoever can replace an archive in a release can replace its
`.sha256` too. The trust anchor of an update is this repository on GitHub,
and a compromised forge account is a non-goal. A signature by a CI secret,
or a check of the attestation inside the updater, has the same anchor, so
neither is added. A signature by an offline key is the option to reopen if
Ralphy is ever distributed outside GitHub. Code signing (Authenticode,
macOS notarization) is an install-experience question, not an integrity
one, and is not decided here.

Amended 2026-10-14 (ADR-0056 §12): the install scripts. An operator who
pipes `install.sh` or `install.ps1` into a shell runs that text with no
check, before any Ralphy binary exists. Its trust anchor is the `main`
branch of this repository: the same anchor as a release, because a
release is built from `main`. No
checksum of the script is published, because it would come from the same
place as the script. The script verifies the archive's SHA-256 as the
updater does, with the same limit. The script is served over HTTPS only,
and the README tells the operator who wants to read it first to download
it, read it, and then run it. The script asks before it installs as root
or as an administrator, and it never runs `sudo`. When the operator asked
for the daemon, it runs `loginctl enable-linger`, which needs no root on
most distributions; when that fails, it says to use `sudo`.

**D13. `unsafe` Rust is for FFI only.** It lives in named modules, and every
block has a `SAFETY` comment.

**D14. A security fix is proven and announced.** It ships with a test that
was seen red, and with a `kind: security` changelog fragment. A finding that
is accepted without a fix is recorded, with the reasoning, in the ADR of its
surface.

### What Ralphy does not defend against

- **Another user on the same machine, under the default policy.** Use
  `require-login` or `require-token`.
- **The agent itself.** The guard reduces mistakes and the effect of a
  prompt injection. It is not a sandbox, and a determined agent can work
  around it.
- **Perfect prompt-injection prevention.** No filter can prove that a model
  ignores every hostile sentence. D5 and D6 are layers, not proof.
- **A compromised operator account, forge account, or vendor service.**
- **Denial of service from the internet.** The daemon is not built to face
  the internet directly. A tunnel with login is the supported way to reach
  it from outside.
- **Encryption at rest.** Ralphy's stores are plain files protected by the
  OS account.

## Consequences

- This ADR is the index of the security model. The detail of each surface
  stays in that surface's ADR. A new security decision for one surface goes
  in that ADR, and changes a premise here only when it changes the model.
- `SECURITY.md` is the summary for users and for people who report a
  vulnerability. It states only what is true today: a premise with an open
  gap below is written there with its gap, or not at all. A change that
  adds, removes or closes a gap in a protection that `SECURITY.md` names
  updates `SECURITY.md` in the same change.
- `docs/ARCHITECTURE.md` §9 maps each boundary to its control and its ADR.
- The gaps under Compliance become issues. While a gap is open, the premise
  it breaks is a target, not a fact. Each fix that closes a gap updates its
  Compliance line in the same change.

## Considered options

- **Write the premises in ARCHITECTURE.md only.** Rejected: ARCHITECTURE.md
  is a map that points to decisions. The premises are decisions with real
  trade-offs (D1, D6), so they need an ADR that can be amended.
- **Amend ADR-0032 again.** Rejected: ADR-0032 is the daemon. The agent
  session (D5, D6) and the distribution chain (D12) are not the daemon, and
  ADR-0032 already holds seven amendments.
- **Run every agent session in a sandbox (container or VM) by default.**
  Not decided here. The vendor CLIs need the operator's toolchain and
  credentials, and Windows has no container that is portable to the other
  two platforms. A sandbox as an opt-in is a separate decision.

## Compliance

- D1: not checked by code: no check knows which keys lower the posture.
  `queue.trust_all_comments` is in `LOCAL_ONLY_KEYS`
  (`crates/ralphy-daemon/src/dispatch/argv.rs`), so the ADE cannot
  set it (`config_argv_refuses_local_only_keys`), and its row is read-only
  (`every_settable_key_the_panel_offers_is_a_key_the_cli_accepts`,
  `ui-tests/wb-settings.test.mjs`).
- D2: not checked by code: a new route or a new bind path is reviewed in the
  PR. Accepted: `/api/session` tells a caller before login whether a
  password is set (audit F15); the login screen needs it.
- D3: partly checked: a new `git`, `gh` or `ssh` spawn site fails
  `spawn_sites_match_the_baseline` (`crates/xtask/tests/ratchets/`), and a
  new subprocess anywhere is flagged by `xtask capabilities`. "The browser
  reaches only the daemon" is held by the CSP's `connect-src 'self'` (see
  D10).
- D4: not checked by code: a new write path is reviewed in the PR.
- D5: checked for triage. Ralphy reads each thread with
  `authorAssociation` and gives the session a JSON block in which each
  outsider's comment is marked (`parse_issue_thread_marks_outsiders`,
  `render_triage_threads_marks_and_escapes`); the charter does not fetch
  the thread (`the_triage_charter_never_fetches_the_comment_thread`); under
  `--yes` a consolidation that draws on an outsider's comment, an unknown
  comment or an unread thread is held for the operator
  (`yes_holds_a_consolidation_that_drew_on_an_outsider`). Accepted: the
  agent reports `drew_on` itself, so an injected prompt could leave an id
  out (see "What Ralphy does not defend against"). Accepted: triage
  attachments come from every comment
  (`crates/ralphy-core/src/github/attachments.rs`), within the host, format
  and size limits of ADR-0025.
- D6: checked for Claude. Every settings file the Claude adapter writes
  (execute, plan, and the triage, consolidate, diagnose and draft tasks)
  carries the guard's `PreToolUse` hook, and only execute adds
  `--cost-gate` (`every_settings_file_carries_the_guard`). The guard denies
  the `gh pr` write verbs and allows the read verbs and `gh api`
  (`bash_commands_are_refused_or_allowed_by_the_deny_list`); input it cannot
  read is a deny (`unreadable_input_is_a_deny`), and a real Claude Code
  payload is judged by the rules (`a_claude_code_payload_is_judged_by_the_rules`).
  No charter tells the agent to run a denied command
  (`charters_never_tell_the_agent_to_run_a_denied_command`). Opencode:
  checked. Every session carries a `permission.bash` map that denies
  `git push` and the `gh pr` write verbs
  (`every_session_denies_the_forge_writes_and_only_them`,
  `crates/ralphy-agent-opencode/src/command.rs`; the list is
  `DENIED_FORGE_WRITES` in `ralphy-adapter-support`). On a live run (opencode
  1.18.32, FinCal, 2026-10-01) opencode refused `gh pr create --help` and the
  issue still ran to the end (ADR-0005 D5 amendment). Codex: checked. Every
  session writes a `forbidden` exec-policy rule file into its own
  `.codex/rules/`, hidden by a merged `.gitignore`
  (`every_session_installs_the_forge_rules`,
  `the_rule_file_is_written_and_hidden_from_git`). On a live run (codex-cli
  0.159.2, FinCal, 2026-10-01) Codex refused `gh pr create --help` and
  `git push --dry-run`, and the issue ran to the end (ADR-0004 amendment of
  2026-10-01).
  Copilot: checked. Every session carries one `--deny-tool=shell(<command>:*)`
  per entry (`every_session_denies_the_forge_writes`,
  `crates/ralphy-agent-copilot/src/command.rs`). CLI 1.0.90 refuses `git push`
  and the `gh pr` write verbs; CLI 1.0.75 refuses only `git push`. A live run
  on 1.0.75 (FinCal, 2026-10-01) ran to the end with the rules on (ADR-0041 D7
  amendment). Kimi: accepted, no mechanism is known. A vendor rule matches
  the start of a command, so a global flag (`gh -R o/r pr create`) or a
  wrapper (`bash -c`) gets past it: a layer, not proof. Accepted too: hook input is not authenticated (a
  process with `RALPHY_FLAG_FILE` set can write the stop flag) and the guard
  trusts the payload's `cwd`; both come from the operator zone.
  A guard hook that cannot start fails open in Claude Code (M1 in
  `docs/research/claude-hook-probes-2026-10-28.md`). Closed by #767: every
  Claude session of a run, and of `triage`, `init` and `consolidate`,
  holds its prompt until its first hook event (`SessionStart`) comes in,
  and refuses to start when none comes in 30 s, when `disableAllHooks` is
  set, or when Claude Code is older than 2.1.139. A console of the
  ADE is not refused by this check. Since #769 it shows a warning dot
  (the silent agent block) when its hooks do not report. The refusal stops the run and leaves the issue untouched. A
  local-only setting (`claude.run_without_guard_proof_i_understand_the_risk`)
  lets the session go on with a warning event. Live runs on Windows and WSL
  are in the same record, `## Live results — runs (#767)`.
- D7: checked. A new read of a secret-named environment variable is
  flagged by `xtask capabilities`. The run captures the events and Telegram
  tokens, then removes both from its environment before it spawns a child
  (`strip_secret_tokens_from_env_removes_both`); `triage`, `init` and
  `consolidate`, which read neither token, remove both before they start
  (`agent_commands_outside_run_strip_the_secret_tokens`). The daemon reads
  the Telegram token of its environment once, at boot, and each spawn in
  `ralphy-daemon` removes the daemon, events and Telegram tokens from its
  child (`child_env::SECRET_ENV`; `a_console_gets_none_of_the_daemons_secrets`,
  `spawned_child_does_not_inherit_the_token`). `ralphy_daemon::run` also
  removes the three tokens from the daemon's own environment before the
  runtime starts, so the `git`, `--version` and hook start-check children
  that `ralphy-git-read`, `ralphy-usage-scan` and `ralphy-proc-util` start
  for the daemon get none of them (`child_env::take_boot_secrets`;
  `boot_secrets_are_taken_and_removed`,
  `boot_children_get_none_of_the_daemons_secrets`). One owner-only writer,
  `crates/ralphy-daemon/src/owner_only.rs`, serves every store of the
  daemon and the CLI's events and Telegram stores: the file is created
  `0600` before a byte is written on Linux and macOS
  (`write_owner_only_creates_the_file_0600`, which reads the mode at
  creation), gets a protected DACL while still empty on Windows
  (`write_owner_only_is_protected`), and the store directory is `0700` on
  unix (`the_saved_store_is_owner_only`, `the_saved_config_is_owner_only`).
  Accepted: the peer store directory is shared across a WSL/Windows mount
  and keeps a plain create; the SSH key is written by `ssh-keygen` and
  restricted after. Accepted: the operator's forge and vendor credentials
  reach the agent.
- D8: not checked by code for the agent. Ralphy's own push has one call site
  (`crates/ralphy-core/src/sync.rs:390`), held by
  `spawn_sites_match_the_baseline`.
- D9: checked. A new URL host is flagged by `xtask capabilities`. The
  models.dev read is capped at `MAX_MODELS_DEV_BYTES`
  (`crates/ralphy-pricing/src/fetch.rs`); a larger body fails the fetch and
  leaves the cache unchanged (`an_oversized_body_fails_and_leaves_the_cache`).
  Ingest skips a row with a negative or non-finite price like a malformed
  row (`negative_price_rows_are_skipped`).
- D10: checked by `every_response_carries_the_security_headers` and
  `no_shell_carries_an_inline_event_handler`
  (`crates/ralphy-daemon/src/tests/`); a new `eval` or `new Function` is
  flagged by `xtask capabilities`. `'unsafe-eval'` stays in `script-src`
  for Alpine and Monaco (accepted). The context menu (`app.js`
  `renderMenu`) and the console key bar (`wb-console.js` `key()`) build
  their icons as elements and their text with `textContent`
  (`renderMenu sets a label as text, never as markup` in
  `ui-tests/app.test.mjs`, `no_menu_or_key_sink_takes_a_template_string`).
  Accepted: the `wb-viewer.js` templates interpolate only helper literals
  and the `ENCODINGS` constant. `connect-src` is `'self'` alone
  (`every_response_carries_the_security_headers`). Every ADE socket is
  built from `location.host`, so the daemon's own origin is the whole set,
  and no list of hosts or ports is computed: a computed list could not name
  a dev tunnel, which rewrites `Host`. Measured on 2026-10-01 with
  `tests/browser/security/wb_csp_connect.py` in Playwright Chromium, Firefox
  and WebKit, on loopback, through ngrok (a declared host) and through dev
  tunnels: the ADE socket opens (`'self'` covers a same-origin `ws:`
  and `wss:` in all three engines), and a socket to another host, or to the
  same host on another port, is refused. Accepted: notes
  rely on the link-scheme allowlist (`wb-notes.js:1569-1604`).
- D11: checked. One cap, `MAX_COMMAND_BYTES` in
  `crates/ralphy-daemon/src/tree.rs` (the base64 size of a 4 MiB image plus
  64 KiB, `max_command_bytes_is_derived_from_the_image_cap`), applies to
  a frame of any channel of `/ws` (the peer relay included) and
  `/api/peer/command`. A larger frame is refused
  (`a_joined_frame_past_the_cap_is_refused`) and a larger body is answered `413`
  (`peer_command_refuses_a_body_over_the_cap`); a 4 MiB paste still passes
  (`a_4_mib_image_paste_still_replies`, `peer_command_takes_a_4_mib_image`).
  A file upload (ADR-0036, amendment of 2026-10-19) sends parts of at most
  1 MiB under the same cap. The whole file has its own cap,
  `files.upload_max_mb` (default 25), and the daemon never reads it above
  1024.
  Measured before the fix: `/api/peer/command` answered `413` to a forwarded
  4 MiB `image.write` under axum's 2 MB default. Accepted: the socket `/ws`
  keeps the cap of the frame reader (`mux::MAX_MESSAGE`); a bare frame has
  a smaller one.
- D12: checked by `.github/workflows/security.yml` (cargo-deny, gitleaks,
  zizmor, dependency review, osv-scanner) and `.github/workflows/codeql.yml`.
  `crates/ralphy-daemon/assets/ui/vendor/manifest.json` records the
  library, version, source and SHA-256 of every vendored file;
  `vendored_files_match_the_manifest` recomputes the hashes and fails on a
  file the manifest does not name. The `vendored-libraries` job turns the
  manifest into an npm lockfile (`xtask vendor-lock`) and runs
  `osv-scanner` over it on every trigger, the daily schedule included.
  Dependabot watches npm for `vendor-build/crepe`. `refresh-seed.yml` starts
  with `permissions: {}`, grants write on its job only, and has a timeout.
  The bootstrap-icons and devicon stylesheets differ from upstream in one
  place, the `@font-face` font list; the manifest says so. Accepted (review
  of 2026-10-01): the updater trusts a checksum from the same release as the
  archive.
- D13: checked by the compiler. The root `Cargo.toml` sets
  `unsafe_code = "deny"` in `[workspace.lints.rust]` and every member
  inherits it; each FFI function or module that has `unsafe` carries an
  `allow` whose `reason` names the FFI, and each `unsafe` block a
  `// SAFETY:` comment. A new `unsafe` is also flagged by
  `xtask capabilities`.
- D13, amendment of 2026-10-24: not checked by code: the custody check is
  pinned by a test of the suspend entry point; the FFI module is reviewed
  in the PR.
- D13, amendment of 2026-11-15: not checked by code: the freeze and end entry
  points take a container, pinned by their test; the FFI module is reviewed
  in the PR.
- D14: not checked by code: manual, reviewed in the PR.

## Amendment 2026-10-24 — D13: an undocumented OS call, and processes in custody

Changes D13, by ADR-0083 (proposed). D13 stays: `unsafe` is for FFI only. It
gains two rules for the code that suspends an idle console.

- An undocumented operating system call (the Windows process state-change
  object in `ntdll`) is allowed only when no documented call does the job,
  only behind one named FFI module, and only with a fallback that turns the
  feature off. If the call is missing or fails, the console is not suspended;
  the code never falls back to a means that can leave a process stopped for
  good.
- The daemon suspends, resumes or ends only a process that is in its custody
  record and that matches its PID, creation time and executable. A PID alone
  is never enough, because the system can give it to another process.

## Amendment 2026-10-28 — D6: a guard that cannot start fails open

Changes D6. Measured facts:
[the hook probes of 2026-10-28](../research/claude-hook-probes-2026-10-28.md).

**The gap.** D6 says the guard fails closed. That holds for input the guard
cannot read. It does not hold for a guard that cannot start: Claude Code
treats a hook that exits with a code other than 0 or 2 as a non-blocking
error and runs the tool (M1). The guard cannot start when its command names
a path the shell cannot run. That happened on Windows: `ralphy daemon
install` registered the daemon with the `\\?\C:\…` form of its path, a run
the daemon started inherited it, and Git Bash cannot run that form (exit
127). So a run started from the ADE, on a machine set up that way,
very probably ran with no guard and no warning. The path is fixed by commit
`d66214e2`. The gap stays for any other cause: a binary that was removed, a
Claude Code older than 2.1.139 given the exec form (M2), or
`disableAllHooks` (M4).

**D6, added: an unattended session does not begin its work until its hooks
prove they run.** This holds for every unattended session whose guard is a
hook: for Claude, plan, execute, triage, diagnose, draft and consolidate.

1. **The form fits the version.** The adapter reads the vendor CLI's
   version and writes the hook form that version runs (ADR-0040 C12). For
   Claude Code, the exec form from 2.1.139 on (M2). When the version is
   older, or cannot be read, the shell form is written, and the session is
   refused: Ralphy cannot prove that a shell form runs in the vendor's own
   shell (ADR-0040 C12, item 4).
2. **The first hook event arrives before the prompt.** The guard and the
   state hook are in the same settings file and run the same program in the
   same form. So the session's `SessionStart` line in its status file proves
   that the file was loaded, that hooks are on, and that the program runs,
   whatever the cause would have been: a bad path, a removed binary, a form
   the CLI does not run, `disableAllHooks`, or a switch Ralphy does not know.
   The adapter waits up to 30 seconds for that line before it sends the
   prompt. Without it, the adapter ends the session.

A refused session is a fatal error of the run, not an outcome of the issue:
the run stops, the repository is restored, and the issue is left as it was,
because the fault is in the machine, not in the issue. The error names the
cause and the way out. Ralphy reads the known switches (`disableAllHooks` in
the user and project settings) only to name the cause; it never decides from
them, because the vendor resolves its settings in more places than Ralphy
can follow.

**Why before the work, and never in the middle of it.** A hook that blocks
every tool call in an open session leaves the operator with no way out but
editing the hooks by hand. So a hook that cannot run is refused before the
session does anything, and never turns into a block of each tool call. A
console is not refused at all, because an operator is watching it: a
console whose hooks do not run is silent (ADR-0059, amendment of
2026-10-28), and the operator sees the warning.

**The operator can still run without the proof (D1).** A setting with a
long, literal name (for example `claude.run_without_guard_proof`; the issue
fixes the name) lets the session go on when the proof fails. It removes the
refusal only: Ralphy still writes the guard and the state hooks, and they
protect the session if they run. Each session that goes on without the proof
writes a warning, with the cause, to the run's log and to the run's events.
The setting is local-only: the ADE shows it read-only, and only
`ralphy config set` changes it.

**D14.** The fix in `d66214e2` closed a path to an unguarded run, so its
changelog fragment is `kind: security`.

## Amendment 2026-10-29 — an accepted, limited risk: Codex hook trust

Codex runs no hook unless it is given `--dangerously-bypass-hook-trust`, and
Ralphy passes that flag to Codex consoles and runs so that their status
hooks run (ADR-0085). The flag turns off Codex's trust prompt for every hook
that Codex loads. This is an accepted risk, and it is limited: the hooks in
the user's own `~/.codex` run without a prompt, because the user wrote them.
Ralphy does not pass the flag when, at launch, the console's or the run's
folder, or a folder above it up to the one with `.git`, has a
`.codex/hooks.json` or a `.codex/config.toml` with a `hooks` key at its top
level (ADR-0085, amendment of 2026-10-29). That is all the check covers.
These cases are not measured, and are accepted for now:

- hooks that a Codex plugin brings, which the flag also turns on;
- a `hooks` key inside a nested table of `config.toml`, such as a profile;
- hooks that are added to the project after the launch, for example by the
  agent or by a `git pull`;
- folders above the one with `.git`, which Codex also reads when the user
  sets `project_root_markers` to a marker that is higher up.

## Amendment 2026-11-03 — D7: the Telegram token in the daemon store

The Telegram token now lives in the daemon store, `<store>/telegram.toml`
(ADR-0007 D2, amendment of 2026-11-03), written owner-only like every secret
there. The one-time copy of the old file is written owner-only too, and only
into the operator's own store, so a test's store never holds the operator's
token. The old file is kept until `ralphy telegram disable` or
`ralphy uninstall --purge` removes it, as a second owner-only copy. The reason
of an `off` Telegram state and the path the daemon reports never hold the
token: a reason is a fixed word, never the parser's error text, which quotes
the line it failed on.

## Amendment 2026-11-07 — D7: the page may send the Telegram token

Settings, Telegram sets up the bot of the daemon (ADR-0085, amendment of
2026-11-07). The page sends the token once, in the body of
`POST /api/telegram/bot`. The daemon refuses it on a request that may have
crossed a network in clear text, as it refuses the password of a host
(`request_may_carry_a_secret`). It writes the token owner-only, and no route
returns it: the page shows the bot's name, which `getMe` gives. An error
from the Bot API is redacted before it is logged or returned, because the
request URL holds the token. The routes are behind the guard of every route,
so only a logged-in page, a bearer, or the local machine under the
`localhost` policy may set or remove the bot.

## Amendment 2026-11-15 — D13: the job freeze, and a container the daemon made

Changes the amendment of 2026-10-24 to D13, by ADR-0088 and the ADR-0083
amendment of 2026-11-15 (both proposed). D13 stays: `unsafe` is for FFI only.

- Suspended is built last, and only if measurements justify it (ADR-0083
  amendment of 2026-11-15, slice 3). If it is built, the undocumented call
  that suspends a console is the job freeze
  (`NtSetInformationJobObject` with `JobObjectFreezeInformation`) on the
  console's job object, which has `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: if
  the daemon dies, the job's last handle closes and the tree ends, so it is
  never left stopped. The process state-change object stays allowed as the
  fallback. The other conditions of 2026-10-24 stay: one named FFI module,
  no documented call that does the job, and a failure turns the feature off.
- The daemon suspends, resumes or ends only a container it made for one of
  its consoles (ADR-0088 D5). It never signals or terminates a PID that it
  read from a list. This replaces the custody check by PID, creation time and
  executable, which remains only for the root of a console in
  `process-group` mode.
- A console's job allows breakaway only on request, so `ralphy daemon
  restart` run inside a console keeps working. A process that asks for it
  leaves the console. The CLI refuses its verbs that act when it runs inside
  a console (`RALPHY_CONSOLE_ID`); this guards against a mistake, not against
  an agent that wants harm: the zone "the agent session" acts as the operator.

## Amendment 2026-11-15 — D10: an HTML file of the repository, in a frame with no rights

Changes D10. D10 stays: the ADE runs no script it did not ship. It
gains one place that shows a document from outside: the file pane renders a
`.html` or `.htm` file of the repository, as it renders markdown. Such a file
is a whole document with its own style sheet, so it cannot go through
DOMPurify into the page: its rules for `body` and `:root` would style the
ADE.

**The decision.** The page shows the file in an
`<iframe sandbox srcdoc>`. Three rules hold together.

1. **The `sandbox` attribute is empty.** The document gets an opaque origin
   and none of the rights: no script, no form, no pop-up, no navigation of
   the page. A right is never added to this frame. A document that needs
   script is shown by the other frame of ADR-0089, from a route.
2. **The page adds a policy to the document.** Its first element in `<head>`
   is a `<meta http-equiv="Content-Security-Policy">` with
   `default-src 'none'; style-src 'unsafe-inline'; img-src data:`. The
   document keeps its inline style and its `data:` images, and it can send no
   request. When the daemon has remote images on (ADR-0032 amendment §F),
   `img-src` gains `https:`, as the policy of the page does for markdown. The
   page asks the daemon (`GET /api/security/state`) each time it draws the
   file, and no answer means off. The frame also inherits the policy of the
   page, so the stricter of the two holds.
3. **The page rewrites the links.** A link to a fragment (`#part`) becomes
   `about:srcdoc#part`. Every other link loses its `href`.

The page reads the file with the browser's own `DOMParser` before it builds
the frame, so the parser that edits the document is the parser that shows
it. The text comes through `file.read`, and no route serves it: the reasons
of ADR-0049 §2 hold for HTML as they hold for an image. An `<img>` with a
path inside the repository becomes a `data:` URL through `file.image`, as in
markdown (ADR-0049 §5).

**Measured facts.** Playwright Chromium 148, Firefox 150 and WebKit 26.4, on
Windows, on loopback, with the policy of `routes/headers.rs`, 2026-11-15.

- The frame draws the document with its style in the three engines. The
  policy of the page does not block a `srcdoc` frame.
- In the three engines the frame runs no `<script>` and no `onerror`, follows
  no `meta refresh`, sends no form, opens no pop-up, does not navigate the
  page, and loads nothing from another origin.
- A click on `<a href="#part">` does not scroll. The frame leaves the
  document, in the three engines: the link is resolved against the URL of
  the page. `about:srcdoc#part` scrolls in the three. `<base>` cannot fix
  it, because the frame inherits `base-uri 'none'`. A `blob:` URL cannot
  either: the fragment link does nothing in Chromium and Firefox, and WebKit
  does not draw the document.
- Without rule 2, the document sends GET requests to the daemon's own origin
  (an image, a style sheet, a nested frame). WebKit sends the session cookie
  with them, though it is `SameSite=Strict`; Chromium and Firefox send no
  cookie. With rule 2 none of these requests leaves, in the three engines.
- Rule 2 does not stop a navigation. A click on a link to the daemon's
  origin sends the GET, with the cookie in WebKit. Rule 3 is the control for
  that.

**Limits, accepted.** A script in the document does not run. A style sheet
in another file and an image named in CSS do not load. An image from the web
loads only with remote images on. With that option on, and the page reached
over `https` (a tunnel), an image of the document can name the daemon's own
origin, as an image in markdown always can; this case is not measured. The find bar and the heading index of the pane do not reach the
document, so the pane does not show them for this kind; the browser's own
find does reach it.

**Rejected.**

- *DOMPurify into the page, or into a shadow root.* A shadow root keeps the
  style apart but shares the origin and the cookie, and the whole control
  would be the sanitizer.
- *A route that serves the file*, with a `sandbox` response header. It is
  the route ADR-0049 §2 refused, and in Chromium and Firefox the frame sends
  no cookie, so the route would need a token in the URL.
- *A script added to the document.* It needs `allow-scripts`, which leaves
  the policy as the only control on the document's own script.
- *An HTML library in the daemon* that puts the images into the document.
  The page already resolves the images of markdown, so this would be the
  same rule written twice. It is the way to take when a document needs its
  style sheets and CSS images; it then replaces the resolver of both panes.

**Compliance.** Checked by `ui-tests/wb-viewer-html.test.mjs` (the policy is
the first element of the head, a fragment link is rewritten, any other link
has no `href`, the frame has an empty `sandbox`, the policy takes `https:`
only when the daemon allows web images), and in the three engines
by `tests/browser/files/wb_html_file.py`, which opens a hostile file in a
real daemon and lists the requests of the frame that the daemon answers.

## Amendment 2026-11-16 — D13: a restart from inside a console

Changes one sentence of the amendment of 2026-11-15 to D13, by the ADR-0083
amendment of 2026-11-16 (proposed). Breakaway on request does not by itself
keep `ralphy daemon restart` working inside a console: the command ends with
the old daemon. A coordinator started outside the console's container does
the restart (ADR-0083 D18). The job handle of a console lives only in the
daemon (ADR-0088 D2).

## Amendment 2026-11-30 — D1 and D2: a shared host

ADR-0032, amendment "several operators on one shared host", records two
decisions under this model. D1: on a shared host, `require-login` is the
default, not an opt-in (S4), because the risk is one person against another.
D2: a login over plain http on the local network is a declared risk, not a
refusal (S6). The login page says so, "keep me signed in" is refused on such
a request, and the cookie of one daemon reaches the other daemons of the
same host name. A dev tunnel removes the risk. The daemon still does no TLS.
The public route `GET /api/neighbor` (S7) answers only a name, an avatar and
a port.

## Amendment 2026-12-05 — D12: a dated exception for the MCP SDK

ADR-0076 D6 takes `rmcp`, the official Rust SDK of the Model Context
Protocol, as the daemon's MCP server. It passes D12 (crates.io, licence,
RustSec) but adds a second version of seven crates: `sha2`, `digest`,
`block-buffer`, `crypto-common`, `cpufeatures`, `rand` and `rand_core`
(measured 2026-12-05, rmcp 3.12.1). Ralphy cannot remove them: its own
`sha1` and `rand` come from axum 0.8.9 and tungstenite 0.29.

- The pull request that adds `rmcp` adds these seven entries to `skip` in
  `deny.toml`, each with the reason "rmcp; ends with the axum release on
  tungstenite 0.30 (#443)". This is the one exception to "this list only
  shrinks", and it is decided here, not in that pull request.
- The exception ends with the axum release that moves to tungstenite 0.30:
  the same pull request moves Ralphy's RustCrypto crates (#443) and removes
  the seven entries. CI's `unnecessary-skip` check fails any entry left
  behind.
- `rmcp` is pinned to a minor version and updated by hand, with review,
  like a vendored library: it releases often and had three major versions
  in 2026.

## Amendment 2026-12-10 — D12: a dated exception for the `age` library

ADR-0092 D5 writes the vault with `age`, the Rust library of the age format.
`age` 0.13 passes D12 (crates.io, the licence MIT OR Apache-2.0, RustSec)
but adds a second version of ten crates (measured 2026-12-10, age 0.13.0
with no default features): `digest`, `sha2`, `hmac`, `pbkdf2`,
`block-buffer`, `crypto-common`, `cpufeatures`, `rand`, `rand_core` and
`toml`. Ralphy cannot remove them: its own `sha1`, `hmac`, `pbkdf2` and
`sha2` share one `digest` 0.10 tree with the `sha1` of axum 0.8 and
tungstenite 0.29, and `toml` 0.5 comes from the proc-macros of age's i18n
crates. `age` 0.12.1 and 0.11.5 add nine duplicates each, so an older
version does not help.

- Seven of these crates (`sha2`, `digest`, `block-buffer`,
  `crypto-common`, `cpufeatures`, `rand` and `rand_core`) are the crates
  of the `rmcp` exception of 2026-12-05, at the newer versions age 0.13
  asks for. `hmac`, `pbkdf2` and `toml` are new to the list.
- The pull request that adds `age` adds these ten entries to `skip` in
  `deny.toml`. The nine RustCrypto and `rand` entries have the reason
  "age 0.13; ends with the RustCrypto migration (#443)"; `toml@0.5.11` has
  the reason "age 0.13 i18n proc-macros, build time only". Like the `rmcp`
  exception, this one is decided here, not in that pull request.
- The RustCrypto and `rand` entries end with #443, which moves Ralphy's
  own RustCrypto crates to `digest` 0.11. CI's `unnecessary-skip` check
  fails any entry left behind. `toml` 0.5 ends with an `i18n-embed`
  release on a newer `toml`.
- The cost in size: 81 new crates in `Cargo.lock`, plus the ten second
  versions. Among them are `hpke`, `ml-kem` and `x-wing` (the
  post-quantum key), `scrypt`, and the i18n group (`i18n-embed`,
  `fluent`, `rust-embed`). The update moves `futures-channel` from 0.3.32
  to 0.3.34.
- `age` is pinned to a minor version and updated by hand, with review,
  like a vendored library.

## Amendment 2026-12-10 — a peer daemon and the vault

The zone "A peer daemon" trusts a peer as much as the local daemon, but the
daemon token cannot tell a peer from the CLI. So for the vault, a peer
that relays a verb of the operator is trusted as the operator only with a
**relay grant**: a token this daemon made when the relayed request gave the
vault password, bound to one checkout, and kept owner-only on both hosts
until a new password, a conflict pick or a closed vault ends it (ADR-0092
D10a, changed 2026-12-11). Without a grant, the relay reaches only the verbs
that need no open vault or that give the password. Each hop applies the
clear-text rule of D2 to the request it receives (ADR-0092 D10b).

## Amendment 2026-12-12 — D7, D8 and D9: cloud storage (ADR-0103, proposed)

- D7: the refresh token of the **storage provider** is a secret Ralphy owns.
  It is stored owner-only in the daemon store, removed from every child's
  environment, and never in a log, an event, an error or the UI. The OAuth
  client id and client secret embedded in an adapter are not secrets: the
  provider treats such a client as one that cannot keep a secret.
- D8: once the operator turns on a **cloud space** for a daemon, the daemon
  sends that space's files to the operator's own storage provider without a
  further action. The opt-in is the consent. Only bytes that are already
  encrypted, or that hold no secret, are sent (ADR-0103 D5). Pushes and pull
  requests keep the rule as written.
- D9: the storage provider is a service the operator configured, so it may
  receive the labels of ADR-0103 D4 (a folder name, a remote, a host name).
  Its calls go through the adapter, over HTTPS, with a timeout and a
  response cap above the 20 MB limit of a vault.

## Amendment 2026-12-14 — D8: a main daemon sends for a peer (ADR-0103)

- D8: a **main daemon** may send the vault files of a **peer** that has no
  connection of its own, through its own storage provider. The consent is
  still the peer's own switch. The calls that read the encrypted vault, the
  peer's switch and its list of vaults, and that record the result, accept
  the daemon token, because that token already reads the same file on the
  peer's disk. A call that writes a vault on the peer (an install, a
  restored entry) stays a relayed operator action (ADR-0092 D10a).

## Amendment 2026-12-19 — D9: a local container engine (ADR-0105, proposed)

- D9: a container engine on the daemon's own machine, reached on a
  `unix://` socket, a pipe of this machine (`npipe:////./pipe/<name>`), or
  the engine tunnel of ADR-0105 D2 (`wslc system session run ... docker
  system dial-stdio`), is not an outside service on a network. A pipe path
  with a server name reaches another machine, so it is not used. Its calls keep a timeout, a cap on each answer and a checked
  shape, and need no HTTPS. An engine endpoint of any other scheme is not
  called (ADR-0105 D6).

## Amendment 2026-12-22 — D4: an upload may place a file in `.ralphy`

- D4: the target of `file.upload` may be inside `.ralphy` (ADR-0036,
  amendment of 2026-12-22). `.git` is still refused under every spelling.
  Every other write keeps the denylist of `.git` and `.ralphy`.

## Amendment 2027-01-02 — D6: a push is stopped by git settings, not only by text

**The gap** (#1683). The guard reads the text of a command. It lets a push
pass when the text does not spell it out: `a=push; git $a origin main`,
`git $(echo push) origin main`, the same in PowerShell, and a small program
that starts `git`.

**D6, added: a command that starts unattended agents puts a push block in its
own environment, before it starts any of them.** The commands are `run`,
`triage`, `init` and `consolidate`. Every child inherits the block: the agent,
its tools, and the verify gate. The guard and the vendor deny rules stay.

1. **The block is a git setting.** `url.<blocked>.pushInsteadOf` replaces the
   start of each address of another machine (`https://`, `http://`, `ssh://`,
   `git://`, `git@`) with a scheme that git has no helper for. Each remote of
   the repo also gets a rule with its whole address: git uses the longest
   match, so that rule wins over a `pushInsteadOf` of the operator. A
   `pushurl` gets `insteadOf`, the only rule git reads for it.
2. **It travels in `GIT_CONFIG_PARAMETERS`**, the variable of `git -c`. Git
   does not document its format. The documented `GIT_CONFIG_COUNT` needs
   variables with `KEY` in their name; a vendor CLI that hides such names
   would leave the count alone, and then every `git` fails.
3. **What works stays** (D6a): a fetch, a clone, a push to a local folder, and
   the `gh` commands that find the repo from its remotes.
4. **Ralphy's own push is not touched.** `ralphy sync push` is another
   process, started by the operator. A daemon that an agent of a run starts
   removes the block when it starts.

Measured on 2027-01-02 with git 2.50.1 on Windows and 2.34.1 on WSL: a shell
substitution and a Python program that starts `git` stop before git opens a
connection.

**Accepted:** the block is a protection against a mistake, as the guard is. An
agent that removes the variable on purpose can push. So can one that pushes to
an address that is no remote of the repo and that starts with a host alias, or
with an address that the operator's own `pushInsteadOf` names. A `pushurl` that
is also the start of a fetch address gets no block, because the rule would
break the fetch.

**Not taken.** Comparing the branches of the remote before and after an item
prevents nothing, needs the network, and reports the push of another person.
Refusing a `git` whose subcommand is not a plain word leaves the program case
open.

A repo may turn the block off for its runs (ADR-0093 D7).

Compliance: checked by `crates/ralphy-core/src/git/push_block/tests.rs` and
`crates/ralphy-cli/src/agent_push.rs`.
