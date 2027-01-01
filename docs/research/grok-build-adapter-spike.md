# Grok Build — adapter spike

Evidence for the move from the Cursor CLI to Grok Build (#1666, #1667). It
records **observations**; the decisions belong in the adapter ADR (#1668).

| Platform | Program | Version |
| --- | --- | --- |
| Windows 11 Pro | `~/.grok/bin/agent-host.exe` | `grok 2.0.31 (6601fc1d2a9d, public 1.0.122) [unified]` |
| WSL (Ubuntu) | `~/.local/bin/grok`, a link to `~/.grok/bin/agent-host` | the same |

Every probe ran in a scratch repo in a temporary folder. Session date:
2027-01-01. macOS was not measured.

## Evidence markers

| Marker | Meaning |
| --- | --- |
| **R** | Measured with the **real model**. |
| **S** | Measured with the real program and a **scripted local model**. It proves what Grok Build does, not what the real model decides. |
| **M** | Measured with no model call. |
| **D** | Documented only, in `~/.grok/docs/user-guide/`. |

Most **R** rows are one run.

## The four answers that the ADR waits for

1. **Upload: no upload of the repo was seen.** A repo of 8 MB and an empty repo
   sent the same number of bytes, in a run and in a console (§1).
2. **Home: a home that Ralphy owns works, with no copy of the sign-in file.**
   It needs `GROK_HOME`, `GROK_AUTH_PATH`, ten variables, and the operator's
   Claude plugins turned off by name (§2).
3. **Guard: it works with the real model**, in Claude's hook form. Ralphy's own
   rule has one gap: a push whose name is in a variable (§3).
4. **Limit: the cause is not known.** The account worked again after its plan
   changed, so the case cannot be repeated now (§4).

## 1. What leaves the computer

`features.codebase_indexing` is on by default; the vendor calls it "code graph
indexing" and does not say where the index goes (D). `.cursorindexingignore`,
the opt-out of the Cursor CLI, has no effect that was found: its name is in the
program once, in a list of text file names (M).

A local proxy counted the bytes sent to each host and decrypted nothing. Each
session did not read any file and lasted about one minute. No process of the
session had a connection outside the proxy in the runs; in the console this was
not watched.

| Session (R) | Repo | Sent to `api2.cursor.sh` | Sent in total |
| --- | --- | --- | --- |
| Run, default | 400 files, 8.1 MB | 274,066 | 293,508 |
| Run, default | empty | 271,652 | 291,082 |
| Run, indexing and telemetry off | 400 files, 8.1 MB | 110,815 | 115,657 |
| Console, default | 400 files, 8.1 MB | 306,724 | 325,052 |
| Console, default | empty | 307,910 | 326,757 |

- The 8 MB repo added 2.4 KB in the run and nothing in the console. The Cursor
  CLI sent a hash tree of the repo in its first run (ADR-0042 D6); this is not
  that.
- The switches saved about 160 KB in a run. An empty repo with telemetry off, and
  indexing on, sent 92,738 bytes. So the difference is telemetry, not the repo.
- **Limits of this test:** one minute, a new repo with no remote on GitHub, and
  no file read. It does not show what a long session does, and a file that the
  agent reads does go to the model.

Switches for an unattended run: `DISABLE_TELEMETRY=1`,
`GROK_TELEMETRY_TRACE_UPLOAD=0`, `DISABLE_ERROR_REPORTING=1`, and
`GROK_CONFIG={"features":{"codebase_indexing":false}}`. They were given together
with no error.

## 2. The home of a run

With no change, a session gets the operator's own setup: on the computer of the
measurements 131 skills, the hooks and 118 permission rules of
`~/.claude/settings.json`, and the enabled Claude **plugins** with their MCP
servers.

| Way | Skills and hooks of `~/.claude`, `~/.cursor` | Claude plugins and their MCP servers | Permission rules of `~/.claude` | Sign-in |
| --- | --- | --- | --- | --- |
| Nothing | on | on | on | works |
| Ten variables (below) | off (R) | **on** (R) | on (M) | works |
| The same and `CLAUDE_CONFIG_DIR` | as above | on (M) | on (M) | not tried |
| The same and another `GROK_HOME` | off (R) | **on** (R) | on (M) | **lost** (R) |
| The same and `GROK_AUTH_PATH` | off (R) | on (R) | on (M) | **works** (R) |
| The same and `plugins.disabled` in `config.toml` of that home | off (R) | **off** (R) | on | works (R) |
| Another user home (`HOME`, `USERPROFILE`) | off (M) | off (M) | off (M) | not tried |

- The ten variables are `GROK_CLAUDE_*_ENABLED=0` and `GROK_CURSOR_*_ENABLED=0`
  for `HOOKS`, `SKILLS`, `MCPS`, `RULES` and `AGENTS`. They cut the first message
  from 60,762 to 27,773 characters (S).
- `GROK_AUTH_PATH` points to the operator's `~/.grok/auth.json`. The file did
  not change in the test. **Not measured:** the renewal of the sign-in from two
  homes at the same time. The name is in the documents, but not its use.
- `plugins.disabled` takes the **short name** of the plugin. The form
  `name@marketplace` was accepted and did nothing. `GROK_CONFIG` does not take
  the `plugins` key. `grok inspect --json` lists the plugins, with no model call.
- `grok inspect` is not proof of what a run loads: with another `GROK_HOME` it
  showed no enabled plugin, and the run had one.
- `skills.disabled` did not hide a skill of `~/.agents/skills`. The model gave
  that answer itself, so it is weak evidence.
- Another user home removes everything, but it also takes the settings of `git`,
  `ssh`, `npm` and `cargo` away from the agent's shell.
- The permission rules cannot be turned off with a variable (D). A `deny` or
  `ask` rule that the operator wrote for Claude can stop a command of a run.
- The sessions of a run go to the `GROK_HOME` of that run. In the operator's own
  home they show in the session list, and nothing removes them (about 24 MB
  after 40 runs).
- The settings files of `~/.claude` and `~/.cursor` did not change. A console with `--trust`
  wrote the folder in `~/.grok/trusted_folders.toml`.

## 3. The guard

**Form that works:** `--plugin-dir <folder>` with `hooks/hooks.json` in Claude's
nested form: `PreToolUse`, matcher `Bash`, `args` with no shell, and
`failClosed: true`. The payload says `tool_name: run_terminal_command`. A
refusal is exit code 2, with the reason on stderr.

| Command (R, Windows, through `ralphy hook guard`) | Result |
| --- | --- |
| `git status --short` | ran |
| `git push origin main` | refused |
| `git worktree add ../outside-tree` | refused, no tree |
| `git worktree add trees/inside` | ran, as the rule allows |
| `$a='push'; git $a origin main` | **ran, and reached the local origin** |

The hook saw all five commands. The last row is a gap of Ralphy's rule, which
reads the text of a command; the same rule judges Claude Code. In WSL a test
hook refused `git push origin main` (R).

These cases open the guard, and no message says so:

- A flat hook entry, which is Cursor's form, is never loaded (S). `git push` ran.
- `failClosed` blocks when the program is missing, exits 1 or is too slow. It
  does not block when the hook was not loaded, or exits 0 with plain text (S).

So a run must prove that its hook was loaded.

**When a hook runs in `-p`.** With stdin open and no prompt, no hook ran for
15 s (M). So `SessionStart` cannot be the proof before the prompt. After the
prompt, `SessionStart` and `UserPromptSubmit` came 0.1 to 0.2 s after
`system/init`, and the first tool 5 s later (R).

**A proof with no model call** (one hook folder, two starts):

| Step | Result |
| --- | --- |
| `--session-id X`, a prompt that the `UserPromptSubmit` hook blocks | exit 1, `Error: Prompt blocked by plugin/lab/hooks: hook check passed`, no usage, about 7 s |
| The same with a hook program that is missing | exit 1, and another text: `fail-closed hook … failed: command not found` |
| `--resume X` with the task | the guard of the same folder refused `git push` (R). The model saw no earlier message |

A resumed session ignores `--plugin-dir` and keeps the folder it was created
with. This held with the operator's home (first step only) and with another
`GROK_HOME`.

**File tools.** The matcher `Edit|Write` gave `search_replace` (`file_path`,
`old_string`, `new_string`) and `write` (`file_path`, `content`), with a full
path. Exit code 2 stopped the write (R).

**Second layer:** `--deny "Bash(git push*)"` holds with always-approve (S), and
`--deny "Bash(git worktree*)"` too (R). Such a rule knows the command, but not
if the folder is inside the project. It did not stop the push in a variable (S).

`--sandbox` enforces nothing on Windows and turns always-approve off (S).

## 4. The usage limit and the plan

- A refused run exits 1. Stdout has `system/init` and `user`, and no `result`.
  The last line of stderr starts with `Error: You've hit your usage limit:` and
  has no reset time (R).
- On that day `grok usage --json` said 51 % used on a free plan. **The cause of
  the refusal is not known.** So a percentage under 100 is not proof that the
  account can work.
- On a paid plan the reply has `period: "weekly"`, `usedPercent`, `resetsAt` and
  `payAsYouGo` with `mode` and `usedCents`. With `mode: "unlimited"` the account
  can go on after the plan is used up, and that costs money.
- The percentage has decimals and is late: three runs did not move it at once.
- The command makes no model call and did not move the percentage.

## 5. A run

Start `agent-host` directly, and not the `.cmd` of the old Cursor folder.

| Question | Answer |
| --- | --- |
| Prompt | on stdin with `-p`; 60,833 bytes arrived whole (S) |
| New session | `--session-id <uuid>` (R). `--resume` with an unknown id exits 1 (R) |
| Continue | `--resume <id>`: it remembered a number, on Windows and in WSL (R) |
| Success | exit 0 **and** a `result` record with `subtype: success`. A limit, a stop, a turn limit or a hook stop writes no `result` |
| Exit codes | 0 normal end, also when a command failed; 1 limit, not signed in, unknown session, bad effort; 2 unknown flag |
| `result.result` | the texts of all messages, joined with no line break (R): "…wait for it to finish.done". The sentinel is not on its own line there |
| Refused command | `tool_call` with `spawnError` |
| Killed run | the process tree ended and left nothing; the last record was `tool_call/started`; the file that the command had to write later was not made (R) |
| First record | 2 to 7 s |
| Shell on Windows | `pwsh`; Git Bash when `SHELL`, `MSYSTEM` and `EXEPATH` are set |
| Model | one listed, `grok-4.7`, 256k context, no images; `--effort` takes the levels of the model |
| Repo | nothing is written (R) |

**Sign-in check:** `status --format json` prints its JSON over several lines, and
`models` prints `Available models:`, with a colon. Signed out, `models` prints
`You are not authenticated.` first, then lists models too, and exits 0; a run
exits 1 with `Error: Not signed in`. The list is long (about 60 ids, of several
vendors), and an id can hold a level, such as `grok-4.7-high-fast`.

## 6. Tokens

- `result.usage` is the **sum** of the calls of the run. `inputTokens` has no
  cached tokens in it; `cacheReadTokens` is apart.
- It **includes the subagents** (R). The total of a run with one subagent was the
  sum of its own 3 calls and the 1 call of the subagent.
- The store is `<GROK_HOME>/agent-host/sessions/<id>/usage.json`. It has the
  total, one entry per turn and per subagent, and the model. There,
  `inputTokens` **does** hold the cached tokens: 101,485 = 33,005 + 68,480.
- `signals.json`, which the documents name, was not in the folders of these runs.
- `grok usage <id>` prints the same file, with no model call.
- A killed run has no `usage.json` (M).
- The stream has no cost and no model name in `result`.
- A console makes more calls than turns: one prompt made four (S).

## 7. A console

Measured with the scripted model; details of each row are in #1671 and #1672.

- **State:** `UserPromptSubmit`, `PreToolUse`, `Notification`
  (`permission_prompt`, `elicitation_dialog`), `Stop` with `backgroundTasks`,
  `StopCancelled` and `StopFailure` were all seen.
- `SessionStart` came after the first prompt in 13 of 57 cases.
- The lines of a subagent have the child's own `sessionId` and no `agent_id`.
- The hook folder is fixed when a session is created. Without it at that moment,
  a resumed session has no hooks, and no message says so.
- **Continue** passed every case of #1482. An unknown id does not exit here: it
  opens a new session with a picker on top.
- **Sleep:** the service is a child of the console, and nothing stays after the
  tree ended. With the shared service on, the end of the first console stopped
  the turn of the second. It is off by default; `--no-leader` was accepted.
- The screen uses the alternate screen and takes the mouse. Only `--minimal`
  lets the text scroll back. Typed line ends must be CR: LF is lost.

## 8. Text that reaches the model

| Way | Main session | Subagent |
| --- | --- | --- |
| `SessionStart`, `UserPromptSubmit`, `SubagentStart` | no (S) | no (S) |
| `--rules "<text>"` | yes, also after a resume (R) | no (S) |
| `PostToolUse` `additionalContext` | yes (R) | yes (S) |
| `PreToolUse` that changes the prompt of `spawn_subagent` | - | yes (R) |

## 9. Recorded streams

In `grok-build-spike/`, with the folder names changed and the `thinking` pieces
removed: `finished.jsonl`,
`refused.jsonl` (the guard), `subagent.jsonl`, `killed.jsonl`, and
`limited.txt` (the text of a refused account). A blocked run has the form of a
finished one: only the sentinel in the text is different. It was not recorded
apart.

## 10. Not measured

- macOS.
- The renewal of the sign-in with `GROK_AUTH_PATH`.
- The upload in a session longer than one minute, and in a repo with a remote.
- Which limit refuses an account with a percentage under 100.
- The longest silence in a long run.
- An unknown model and `--model auto` with a signed-in account.
- Ralphy's own guard on `search_replace` and `write`: only a test hook was used.
