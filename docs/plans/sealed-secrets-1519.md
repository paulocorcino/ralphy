# Sealed secrets: the store is sealed to this account on this host (epic #1519) - Staged Program

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/sealed-secrets-1519-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519.md <phase id> <event> "<detail>"
   ```
   Events: `phase-started`, `phase-closed` (with its closing commit or summary), `halted`.
   After a compaction, a resume, or any doubt: read this run log, then the run log of each
   started phase, before the next action.
2. **Phase frontier.** A phase is *ready* when every phase its `Depends on:` names is closed.
   Start ready phases in table order: log `phase-started`, then run that phase plan's own
   `## Execution model` as its parent, from this same session.
   Phases ready together run side by side: their ready stages form one frontier, launched
   longest `chain` first across phases, never more in flight than `Concurrency` below, and each stage is launched, integrated and verified as
   its own phase plan says, in its own phase's tree, under `## Execution policy` § Worktree root.
3. **Phase close.** A phase is closed when its plan's last step is done (end-to-end
   verification, reviewer gate, summary). Log `phase-closed`, then recompute the ready phases.
   A closed phase lives on in git, its run log and its summary; its plan is not read again.
4. **Red.** A phase that halts for a human holds only the phases that depend on it; the others
   go on. Once nothing can run, stop with the halted phase's own message and notification.
5. **After the last phase**, fill `## Program summary` and list what is left for a human (the
   pull requests to open, and their merge order from `## Context`).

## Execution policy
- Concurrency: 1 — stages in flight across every phase that runs; each phase
  plan's own policy governs its stages (retries, stall window, working tree, reviewer).
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519` is the one tree of the program: every phase
  runs in it, one after the other, so the incremental build stays warm and the disk holds one `target/`. The operator
  chose one stage at a time (2026-12-24: 7.6 GB of memory and 70 GB of disk were free). No other tree is made.
  The repo guard refuses a scratch tree, so fault injection runs in place, on the committed clean tree, and each file is
  restored after its fault.

## Context
Epic #1519 seals the secrets of the store, so a copy of `~/.ralphy` opens nothing on another computer or for another
account (ADR-0109), and encrypts the peer key (ADR-0110). Each phase is one issue and one pull request that leaves
`main` working. The order takes the largest risk first: the file format and the first sealing on Windows (B), then the
secrets that other programs read (C).

- **Branches and merges.** The phases run in table order, B, C, A, G, H, F, D, E. Each phase branch starts from the
  closing commit of the row before it (B: from the landing commit of this program), so the pull requests are merged in
  that same order. The parent does not push and opens no pull request: the operator does, or asks for it.
- **Checks sized to the change.** The program before this one ran the whole `gate --fast` in every stage, mostly
  twice, at about 8 minutes each; `doc` and the UI tests alone took 200 s. Here a stage runs the gates that its change
  can break, and the full set runs once per phase. The deep reviewer is kept for B, D and G. The parent does not
  repeat a check that a stamp proves.
- **No release between B and D.** After B, macOS and Linux have no mechanism yet and doctor says "Not protected".
  `release.yml` runs by hand twice: at the end of D, and on the last tip before the tag. Both need a push, so the
  operator starts them or approves them.

Decisions that hold in every phase:

- **1. The record of the first sealing keeps a state per kind of secret.** ADR-0109 D6 says that the store records
  that it is done. One flag, set by phase B, would make phase C refuse the plain files of the secrets that it adds.
- **2. A store with no store key accepts and writes plain files.** Only the daemon makes the store key (ADR-0109 D3),
  and `ralphy daemon setup` or `ralphy run` can write a secret before the first start. Once a kind is recorded as
  sealed, a plain file or a missing store key is an error.
- **3. Each sealed file names the id of its store key,** so a move to a new key that stopped in the middle can be
  finished (phase D).
- **4. The CLI sends its token on 127.0.0.1 only when the daemon asks for it there** (require-token, or a login).
  ADR-0109 D3 says never; phase C amends it.
- **5. After the token is replaced, the old cookie of that login works for 60 s.** Phase F amends ADR-0109 D6.
- **6. The vault header becomes version 3** when the identity is replaced. The operator chose it on 2026-12-24.
- **7. A login secret that does not open never opens the login.** When the policy needs it, the daemon does not start
  and names the secret; in any other case it starts and the attention list names it.
- **8. An older Ralphy cannot read a sealed store.** This is a consequence of ADR-0109, and each changelog text says
  what the operator must know.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| B | `sealed-secrets-1519-b.md` | #1521 | none |
| C | `sealed-secrets-1519-c.md` | #1522 | B |
| A | `sealed-secrets-1519-a.md` | #1520 | none |
| G | `sealed-secrets-1519-g.md` | #1526 | A, C |
| H | `sealed-secrets-1519-h.md` | #1527 | G |
| F | `sealed-secrets-1519-f.md` | #1525 | C |
| D | `sealed-secrets-1519-d.md` | #1523 | B, C, F |
| E | `sealed-secrets-1519-e.md` | #1524 | D |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| B | `sealed-secrets-1519-b.md` | the commit after `2b36b8c31` | closed |
| C | `sealed-secrets-1519-c.md` | the commit after `ecdbe3083` | closed |
| A | `sealed-secrets-1519-a.md` | the commit after `d91bde3cd` | closed |
| G | `sealed-secrets-1519-g.md` | the commit after `43971a3ca` | closed |
| H | `sealed-secrets-1519-h.md` | the commit after `39ccb4b42` | closed |
| F | `sealed-secrets-1519-f.md` | the commit after `cec3f9a4a` | closed |
| D | `sealed-secrets-1519-d.md` | the commit after `8498de0ae` | closed, `release.yml` run open |
| E | `sealed-secrets-1519-e.md` | the commit after `4822c1e16` | closed |

The first `release.yml` run (51879097749, on phase D): Linux 5584 and Windows 5609 tests green, macOS 26 on Apple silicon
5579 of 5580. `1945065cc` fixes the one that failed.

**Left for a person, before a release tag** (no release between the merge of phase B and the merge of phase D):

- A green `release.yml` run on the last branch. Read in its Linux log if the real `systemd-creds` worked.
- Windows over `ssh` with a key: `ralphy daemon describe --with-token`, and the change of the keys file.
- macOS: a new `ssh` session with the peer key, the change of the keys file, and an update of Ralphy on a Mac.
- WSL: the steps in `docs/BUILDING.md`, with a service of the user manager and a session over SSH.
- Telegram and events: one real message and one real event from a store that was in clear before.
- `xtask capabilities` asks a person to approve the new `unsafe` blocks and the dependency on the pull request.

**Limits to write in the release notes:**

- After the update, the browser that opens first stays signed in; the others sign in once more. A script with a copied
  token needs the new one. A vault is replaced at the next typed password: update the other hosts first.
- An older version cannot read a sealed store. The automatic restore of `update-ralphy.ps1` puts an older version back.
- `docs/BUILDING.md` lists what closes a store on each system.

**Follow-up work, in no issue yet unless named:**

- The Secure Enclave on macOS: #1533.
- A way to dismiss a removed host that never comes back; `ralphy doctor` names it for good.
- Done after the program: `POST /api/security/totp/confirm` asks for a code of the live seed that it replaces.
- A move up in WSL can save two of its five calls of the Windows binary.

