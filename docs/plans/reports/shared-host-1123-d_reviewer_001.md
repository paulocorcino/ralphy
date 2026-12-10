pass-with-pending

## Reviewer verdict
First pass (deep, diff 796eca74..d793ae51): pass-with-notes. All 12 checks have a located assertion.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `daemon/shared_host/tests.rs:13` `person_accounts_in_passwd(passwd) == 2` | proven |
| C1.2 | `shared_host/tests.rs:19` `person_accounts_in_dscl(dscl) == 2` | proven |
| C1.3 | `shared_host/tests.rs:33` `person_profiles(&names) == 2` | proven |
| C1.4 | `shared_host/tests.rs:44` table, `is_shared(&facts) == shared` | proven |
| C1.5 | `first_start/install_port.rs:172-173` `bind = "0.0.0.0"` stored, `daemon-require-login` exists | proven |
| C1.6 | `install_port.rs:182-183` no stored bind, no marker | proven |
| C1.7 | `first_start.rs:286-287` not started, output names `ralphy daemon setup` | proven |
| C1.8 | `tests/verbs/daemon_posture.rs:45-47` start refused, stderr names setup, no `daemon.pid` | proven |
| C1.9 | `locate.rs:157,162,166` bind: default, stored, flag wins | proven |
| C1.10 | `install_port.rs:192` the summary line | proven |
| C1.11 | `shared_host/tests.rs:50` `!neighbor_answers(7257, true, |_| true)` | proven |
| C1.12 | `changelog.d/1127.md` `kind: security` | proven |

Fault injection (first pass): M1 `is_shared` `> 1` to `>= 1`, M2 UID 1000 to 999, M3 `check_login_ready` always Ok,
M4 `settle_posture` stores 127.0.0.1, M5 `neighbor_answers` ignores `inside_wsl`: all killed.

Rulings judged: (a) no autostart registration without an authenticator is sound (`after_registration` returns
`AlreadyRegistered` and never starts; the second `install` after `ralphy daemon setup` registers and starts);
(b) a stored `bind` is kept: acceptable. Start gate: the one production caller of `ralphy_daemon::run`
(`daemon.rs:187`) runs `check_login_ready` first; an unreadable seed refuses. `AuthPolicy::for_bind` still refuses a
network bind with no token.

Findings (first pass):
- F1 `shared_host.rs:88-93` `person_profiles` (medium, plan-level): measured on this machine, `ProfileList` has three
  `S-1-5-21-` profiles: `PICHAU`, `Ale`, `CodexSandboxOffline`. The last is a tool's sandbox account; leftovers such
  as `defaultuser0` would count too. This machine would be marked shared.
- F2 `shared_host.rs:98-108,131-139` (medium): the same person's WSL daemon on a port of the range (a fresh WSL
  install takes 7258 under mirrored networking) answers `GET /api/session` and marks a one-person host as shared.
- F3 `first_start.rs:116-120` (low): with an autostart already registered, the marker is set but the old registration
  stays, and "the daemon was not started" is wrong; the next start refuses.
- F4 `shared_host.rs:131-139` (info): inside WSL the probe still runs and its answers are thrown away.

Re-review (deep, fix commit a7808dc3): pass-with-notes. Faults (a) `own_wsl_ports` ignores `nudge` and (b)
`neighbor_answers` ignores `own_wsl` killed; (c) `own_wsl_ports` ignores the loopback condition survived.
- F-R1 `shared_host.rs` `own_wsl_ports` (low): the loopback condition is not pinned; the test helper always uses
  `127.0.0.1`. A peer with a `nudge` is only ever registered on loopback today.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `shared_host.rs:88-93` (F1) | medium | open | yes (regression for a one-person host) | no | which profiles are persons is a design choice |
| `shared_host.rs:98-108,131-139` (F2) | medium | must-fix | yes | yes | skip this machine's WSL peer ports |
| `first_start.rs:116-120` (F3) | low | nice-to-have | no | - | wording; the start refuses safely |
| `shared_host.rs:131-139` (F4) | info | nice-to-have | no | - | time only |
| `own_wsl_ports` (F-R1) | low | nice-to-have | no | - | a nudge peer is always loopback; one fix round used |

## Fixes applied
- F2: commit a7808dc3 `fix(cli): the same person's WSL daemon is not a neighbor`. `own_wsl_ports` /
  `own_wsl_ports_in(store)` read `<store>/peers` and skip the ports of peers with a `nudge` on loopback;
  `neighbor_answers` takes `own_wsl`; `host_facts` takes `store` (`first_start.rs:78`). Test
  `the_same_persons_wsl_daemon_is_not_a_neighbor`; red: `own_wsl_ports` ignores `nudge`.
  Gates after the fix: stage verify green, workspace suite 4036/4036, doctests, `changelog --check`, `verify-all`.

## Resolved by the parent
- F1 cannot be settled from the repo: whether `Ale` is a person, and which Windows profiles are not persons (tool
  sandbox accounts, `defaultuser0`), is context only the person has. It goes to Pending.

## Pending
- `crates/ralphy-cli/src/daemon/shared_host.rs:88-93` `person_profiles` — "ProfileList holds 3 profiles that start
  `S-1-5-21-`: PICHAU, Ale and CodexSandboxOffline ... This machine would be marked shared." Criterion: a regression
  for someone who depends on today's behavior (a one-person Windows host gets a network bind, a required login, and
  an `install` that stops until `ralphy daemon setup`). Established: the rule is the plan's, implemented faithfully;
  the count is measured on this machine. Decision asked: (1) is `Ale` a person who uses this computer; (2) should
  the Windows count skip profiles that are not people, e.g. by a name or SID rule, or by requiring a profile folder
  under the users directory with a recent logon?
