# The daemon keeps one attention list, and every agent state comes from one kind of state source

Status: accepted
Kind: structural
Protects: observability and cost, consistency of the ADE; constraint security

Amended by ADR-0114 (proposed: D3 and the table of F, Grok Build replaces Cursor
and has a state source, `hooks`).

Amended by ADR-0107 (proposed: short memory and a nearly full disk of a
machine are two more sources (D10, D11); their action opens the Resources
tab (D13); they reach Telegram by D14, joined from peers by D10).

Amends ADR-0059 (`blocked` leaves the agent state; one kind of state source;
new fold rules; the vendor table), ADR-0076 D9 and D13 (the attention list
moves here and squads become one more source of it), and ADR-0083 D3 (a
`waiting` agent blocks hibernation).

## Context

An operator runs several agents at once, in consoles and in **runs**, on more
than one machine. What they need to know is short: which agent waits for
them now, and, when they are away from the desk, a message that says so.
Today:

- Only Claude has an **agent state** (ADR-0059). Codex, OpenCode, Kimi,
  Copilot, Cursor and Gemini have none on the run path or in a console
  (`state_source` in `crates/ralphy-daemon/src/agent_state.rs`).
- The run writes its agent state into the **Run snapshot** (`phase.agent`),
  but the ADE does not show it. The Telegram card pushes a run's
  `waiting`; nothing pushes a console's `waiting`, and the daemon cannot send
  a Telegram message at all: the client lives in `crates/ralphy-cli/src/telegram/`.
- **Attention request** is in CONTEXT.md, and ADR-0076 D13 decides a list of
  them, but inside the squads track. An operator with one agent and no fence
  needs the list too.
- `blocked` is in the ADR-0059 vocabulary, but no fold produces it. A blocked
  issue is an outcome of the run (`Outcome::Blocked`, the `Blocked` issue
  status), not something the agent process is doing.
- ADR-0076 D9 plans a second kind of state source, an event stream from an
  `opencode serve` server. `StateSource::Stream` exists in the daemon and
  nothing returns it.

Measured on 2026-10-28 with the real vendor CLIs (Windows 11; WSL
Ubuntu-22.04), with a recorder as the hook command and, where noted, the real
`ralphy hook status`. The reports are local notes of the track; the facts
that decide a rule are below.

| Vendor | Version | Given at launch by | A human is asked | The wait ends | No signal for |
| --- | --- | --- | --- | --- | --- |
| Claude Code | 2.1.312 | `--settings <file>` | `PermissionRequest`; `PreToolUse` of `AskUserQuestion`; `Elicitation` (from the vendor's hooks reference, not measured) | `PostToolUse`; `ElicitationResult` (not measured) | an interrupt (Esc) |
| Codex CLI | 0.160.0 Windows, 0.165.0 WSL | `-c hooks.<Event>=…` and `--dangerously-bypass-hook-trust` (without it no hook runs, and Codex says nothing) | `PermissionRequest` (also under auto-review, with no human); `PreToolUse` of `request_user_input` | `PostToolUse`, only when the tool ends; `Interrupt` | a granted permission |
| OpenCode | 1.19.0 Windows, 1.18.4 WSL | a plugin file named in `OPENCODE_CONFIG_CONTENT`, which the adapter already sets; the user's own plugins still load | `permission.asked`; `question.asked` (TUI only) | `permission.replied`; `question.replied` / `rejected` | — |
| Kimi Code | 0.29.0 | only `[[hooks]]` in `<KIMI_CODE_HOME>/config.toml`; no launch flag | `PermissionRequest`; `PreToolUse` of `AskUserQuestion` | `PermissionResult`; `PostToolUse`; `Interrupt` | — |
| Copilot CLI | 1.0.91 | `--plugin-dir <dir>` with `plugin.json` and `hooks.json` | `Notification` with `permission_prompt` or `elicitation_dialog` (`PermissionRequest` also fires under `--allow-all-tools`, with no dialog) | `PostToolUse`, only when the tool ends | an interrupt; a cancel |
| Cursor CLI | 2026.08.31 | a repo file or the user's file only | nothing: it ignores `PermissionRequest`, and its shell hook fires for every call | — | the wait itself |
| Antigravity `agy` | 1.4.0 | `--add-dir <dir>` with `.agents/hooks.json` | `PreToolUse` of `ask_question`; nothing for a permission prompt | `PostToolUse` | a permission prompt |

Three facts hold for more than one vendor:

- **Stdout.** A permission hook of Claude with empty stdout fails closed, so
  `ralphy hook status` prints `{}`. Kimi adds the `{}` of `UserPromptSubmit`
  to the model's context. `agy` reads `{}` from `PreToolUse` as a refusal
  and blocks every tool. Codex accepts both.
- **Fail closed.** Copilot's `PreToolUse` and `PermissionRequest` deny the
  tool when the hook exits non-zero or its binary is missing. `agy`'s
  `PreToolUse` too.
- **Subagents.** Codex and Kimi give a subagent's events the lead's
  `session_id` (Codex adds `agent_id`); Copilot gives the subagent its own id,
  and a subagent's `Stop` arrives in the middle of the lead's turn.
  `status_line` in `crates/ralphy-cli/src/hook.rs` keeps neither `session_id`
  nor `agent_id`, and keeps `tool_input` only for `AskUserQuestion`.

## Decision

### The agent state

**D1. The agent state has four values: `working`, `waiting`, `done`,
`unknown`.** `blocked` leaves the vocabulary (ADR-0059 §1). A blocked issue
is read from the run's outcome, as an attention request (D8), not from the
agent.

**D2. Every state source is a file that the vendor fills.** The vendor fills
it through a hook command (`ralphy hook status`) or through a plugin that
Ralphy writes and gives at launch (OpenCode). There is no second kind of
source: `StateSource::Stream` is removed, and the OpenCode console does not
run on an `opencode serve` server for its state (ADR-0076 D9).

**D3. Ralphy gives its hooks and plugins at launch, never in the user's
global config of a vendor.** The ways are the ones in the table: a flag, an
environment variable that names a file Ralphy owns, or a folder Ralphy owns.
A vendor whose hooks can only live in the user's own config (Kimi, Cursor)
gets no state source until an amendment decides how. The amendment of
2026-12-20 (F6) decides it for Kimi.

**D4. Only an event that fires only when a human is asked makes `waiting`.**
Each vendor's mapping table picks that event. `PermissionRequest` of Copilot
does not count, because it fires under `--allow-all-tools` with no dialog;
Copilot's `Notification` does. Codex's `PermissionRequest` counts only when
the console's own launch flags say no auto-review; with auto-review it is
`working`. For Claude, `Notification` stays out (ADR-0059 §4).

**D5. A status hook is never registered on an event that blocks the tool
when the hook fails,** unless the vendor has no other event for the same
state. Claude's `PreToolUse` and `PermissionRequest` are such an exception,
and `{}` keeps them open.

**D6. What `ralphy hook status` prints depends on the vendor.** `{}` for
Claude, nothing for every other vendor. The command takes the vendor as an
argument.

**D7. The fold has these rules, for every vendor:**

1. A line from a session other than the console's or the run's lead session
   (by `session_id`, and by `agent_id` where the vendor uses it) never sets
   the state. A `waiting` of a subagent is a `waiting` of the lead: the
   operator answers it in the same console.
2. A `waiting` keeps the state it replaced. Its end event (`PostToolUse`,
   `ElicitationResult`, a reply) gives that state back.
3. A `PostToolUse` of another tool (another `tool_use_id`) does not end a
   `waiting`.
4. An `Interrupt` event is `done`.
5. A vendor that sends no event when the operator grants a permission
   (Codex, Copilot) ends a permission `waiting` at the first input the
   operator writes to that console after it. The state becomes `working`
   with the detail "approved, the tool runs".
6. Claude and Copilot send nothing on an interrupt. Their state stays
   `working` until ADR-0059 §6 ages it into `unknown`. This is a known limit.
   No terminal output, title or vendor transcript fills it.
7. Amendment (2026-12-14): a turn end while a background task runs is not
   `done`. See the amendment at the end.

**D8. The status line keeps `session_id`, `agent_id`, the tool name, the
tool use id, the question text of every vendor, and the notification type.**
Amendment (2026-12-11): the line keeps `model` too, when the agent sends it.

**D9. A source that is not `none` writes a first line when the agent starts.**
A plugin that does not load is silent in every vendor that has one, so the
first line is the only proof (ADR-0059 amendment of 2026-10-28, A2).

### The attention list

**D10. The daemon that hosts a source owns its attention requests.** Each
daemon works out its own list from its consoles and from the run snapshots
of its registered repos, read on a tick of a few seconds. The daemon the
page talks to joins the lists of its peers, as it joins `/api/sessions`. A run in a repo that no
daemon registers is not on any list; it still sends its own Telegram
messages.

**D11. These open an attention request:**

| Source | Ends when |
| --- | --- |
| A console agent `waiting` | the state leaves `waiting`, or the console closes |
| A run agent `waiting` | the snapshot says so |
| A **silent** console | its first status line arrives, or it closes |
| An issue of a run that is `Blocked`, `Hitl` or `NeedsSplit` | the operator dismisses it, a new run works the same issue in the same repo, or the run's folder is removed |
| An agent the idle watchdog reaped | the same as the line above |
| A console whose "tell me when it is done" mark is on, at its next `working → done` from `Stop` | the operator opens the console, or dismisses it |

A finished run's requests come from `<run folder>/snapshot.json`, its last
snapshot, which the run writes when it ends, before it removes the live one
(amendment, Paulo, 2026-10-28).

A usage-limit wait, a plain `done`, a `done` at a session boundary (resume,
clear, compact) and a turn the operator interrupted open nothing. A stalled
squad and an `ask_human` (ADR-0076) are sources when they are built.

**D12. Only a dismissal and the "tell me when it is done" mark are stored.**
Dismissals are an append-only file in the daemon store, keyed by run and
issue. The mark is on the desk record, like the **console name** (ADR-0066),
and turns off when it fires. A live source (a `waiting`, a silent console)
cannot be dismissed: hiding an agent that still waits is the error the list
exists to prevent.

**D13. A request shows what is in the agent state and nothing more:** the
vendor, the console or the issue, the kind of request, its age, and the
one-line detail. Its only action is "go to the console" or "open the run".
Nothing answers the vendor's prompt from the list. The page shows the
number of open requests at the top and in the tab title.

### Telling the operator

**D14. Telegram is the channel for an operator who is away.** A run keeps
sending its own `waiting` message at once, as today. The daemon sends the
console ones: one message per request, two minutes after it opens, and only
if it is still open and the operator is not present. A silent console sends
nothing. The message links to the console.

The operator is **present** when a page has its tab visible and the
operator's last key, click or touch in it is less than five minutes old.
Each page reports both facts to the daemon it is connected to. With no
signal (no page, a peer without the link, a report older than the window)
the operator is not present: one message too many costs less than an agent
that waits all night.

A WSL or SSH peer that is integrated with a main daemon sends no Telegram
message itself (amendment, Paulo, 2026-10-28). A main daemon that has its
own bot claims each peer in its peers folder every minute
(`POST /api/telegram/main {"daemon_id"}`); the claim holds three minutes.
A claim comes only on the machine path, with the daemon's bearer, as one
daemon calls another: a request that carries only a page's session cookie,
or no bearer at all under the localhost policy, is refused (403), so a page
cannot silence a daemon's messages.
While it holds, the peer sends nothing, even with a bot of its own, and the
main sends the peer's console requests under the same rules, with a link to
`?console=<peer daemon_id>/<session id>` on the main's last page. The main
reads them, and the peer's presence (`"present"`), from the peer's
`?local=1` attention list on each tick, so the operator at a page of the
peer is present for the main too. Each daemon has one Telegram state:
`off` (no bot), `sends` (it sends), or `through-main` (a main sends for it);
`ralphy doctor` prints it (the attention panel does not show it). Two
daemons that are each other's peers, both with a bot, do not claim each
other: the one whose daemon id sorts first is the main. An older peer has
no claim route and keeps sending by itself if it has a bot; until both run
the new version the operator may get one message from each. The peer
protocol version does not change. The bot client and its config move from `ralphy-cli` to a crate
that both the CLI and the daemon use (`ralphy-telegram`); it depends on no
other Ralphy crate.

**D15. A browser notification is opt-in,** off by default, and fires only
when the tab is hidden. No Web Push: it needs a vendor push service and an
installed app.

**D16. Telegram only sends.** No reply from Telegram reaches an agent.

### The idle console

**D17. A `waiting` agent blocks hibernation, not suspension** (ADR-0083 D3).
A suspended process keeps its prompt and comes back in under a second; a
hibernated one loses it. `unknown` and `none` keep the ADR-0083 rules.

## Consequences

- ADR-0059 loses `blocked` and gains D4–D9 as fold rules. Its §7 rule, that
  a guessed state is worse than an absent one, is unchanged and decides D7.6.
- ADR-0076 D9 has one kind of source; D13 points here; D17 (the server tree)
  no longer applies to state. The squad tracks of #673 consume this list.
- Issue #675 leaves the squads track and is rewritten against this ADR.
- The v1 vendors are Claude, Codex and OpenCode. Kimi waits for D3 (its hooks
  live only in its home folder). Copilot can follow with a plugin folder.
  Cursor and `agy` stay `none`: neither has an event for a permission prompt,
  and a green dot on a waiting agent is the lie D4 forbids.
- The daemon gains an outgoing call to the Telegram API. ARCHITECTURE.md §6
  and §7 change with it.
- The hook event list of Claude is written in the adapter and in the daemon.
  It gets one shared fixture, like the mapping.

## Considered options

- **Answer from the list, or from Telegram.** Each vendor's prompt is a
  different menu in each version, and a wrong key becomes the operator's
  answer to a permission. A Telegram reply is also a new way for a command to
  reach an agent that runs with its permissions skipped, which ADR-0072
  would have to decide. If it comes, it starts as "allow or deny" for one
  permission, by a button, never free text. OpenCode's server would be the
  easiest vendor for it.
- **Show the full question as a card.** It stores each vendor's question
  JSON for something the one-line detail and "go to the console" already
  give.
- **Telegram for every `waiting`, at once.** An operator at the desk gets a
  buzz for each prompt they are looking at. The two-minute delay drops those.
- **Send only when no page is visible.** A desktop tab left open would stop
  the message to the phone. Presence also needs a recent input (D14).
- **An OpenCode server and its event stream.** It adds a port, a password, a
  process tree to end, and a second kind of source. The plugin gets the same
  events.
- **The terminal as a source** (the structured state sequence some vendors
  write, the title, a spinner). Any program in the PTY can write the same
  bytes, and the hook sources cover the v1 vendors.
- **The vendor's global config.** Ralphy would have to find its own entries
  again to remove them, and a user's edit can break them.

## Compliance

- D1: not checked by code: manual, the vocabulary is reviewed in the PR.
- D2: not checked by code: the daemon matches `session::Agent` exhaustively,
  so a new vendor must name its source; nothing checks that the source is a
  file.
- D3: not checked by code: manual, reviewed in the PR of each vendor.
- D4, D7: checked by the shared mapping fixture of each vendor, which pins
  the fold of the adapter and of the daemon.
- D5, D6: not checked by code: needs a live vendor CLI.
- D10: not checked by code: manual.
- D14: checked by `crates/xtask/tests/crate_dependencies.rs`: `ralphy-telegram`
  has no `ralphy-*` dependency (ARCHITECTURE.md §5). The integrated peer is
  checked by the tests of `telegram_state.rs`, `routes/api_telegram` and
  `attention/telegram/peer_tests.rs`: a claim makes the peer `through-main`
  for three minutes, and the main sends the peer's console request once.
- D16: not checked by code: manual; no inbound Telegram call exists outside
  `ralphy telegram setup`.

## Amendment 2026-10-29 — D2, D3: no hook trust for a project with its own Codex hooks

Decided by the parent agent of the review fixes, on Paulo's request.

Codex runs no hook without `--dangerously-bypass-hook-trust`, so Ralphy
passes it with the status hooks. The flag also runs the project's own hooks,
`<repo>/.codex/hooks.json` and the `hooks` of `<repo>/.codex/config.toml`,
with no trust prompt, even in a project Codex has not trusted (the Codex
spike of 2026-10-28, M1). So Ralphy gives neither the flag nor the status
hooks to a console or a run whose folder, or a folder above it up to the
one with `.git`, has such a file at launch. Only a `hooks` key at the top
level of `config.toml` counts. A `config.toml` that cannot be read or
parsed counts as one. The check does not see a Codex plugin's hooks, a
`hooks` key inside a nested table (a profile), hooks added after the
launch, or folders above the one with `.git` that a user's
`project_root_markers` makes Codex read. These cases are not measured, and
are accepted for now (ADR-0072, amendment of 2026-10-29). The rule is one function,
`hook_form::codex_project_has_hooks` in `ralphy-proc-util`, used by the
daemon and the Codex adapter. Such a console has no state source from its
start: its agent block on `/api/sessions` has `source: "none"` and a reason
that says why, and the console shows the reason where a silent console
shows its own. It is not an attention request (D11), because it would stay
open for the console's whole life and keep the count at the top of the page
above zero. Such a run has no agent state, and its log says why. The user's own
hooks in `~/.codex` still run under the flag: they are the operator's own
choice (ADR-0072, amendment of 2026-10-29).

## Amendment 2026-11-03 — D14: the store holds the bot, "off" says why, and the main sends a bot-less peer's runs

Decided by Paulo on 2026-11-03, after a daemon restarted by the update script
sent no message for a day.

The daemon read its bot from `<store>/telegram.toml` whenever
`RALPHY_DAEMON_DIR` was set, and from the config of `ralphy telegram setup`
otherwise. The update script sets that variable to the operator's own store,
so the restarted daemon read a file that nothing writes, and was `off`. Its
peers were then not claimed, so no daemon of the local fleet sent anything,
and nothing said so.

- **A1. The bot is read from the daemon store** (ADR-0007 D2, amendment of
  2026-11-03): `<store>/telegram.toml`, the same file for the daemon, its
  runs, `ralphy telegram` and `ralphy doctor`. `RALPHY_DAEMON_DIR` only says
  where the store is. A scratch store has no bot because it has no such file.
- **A2. `off` carries a reason:** `not-set-up` (no file, or no token),
  `no-chat`, `unreadable` or `no-store`. A copy of the old file that fails
  is logged when the daemon starts. The reason is a closed set and never holds
  error text, because a TOML error quotes the line it failed on. The JSON is
  `{"state":"off","why":"no-chat"}`; an older daemon ignores `why`, and a
  newer one reads an older `{"state":"off"}` as a reason that is not known.
  The daemon logs its state and the file it reads on its first attention
  tick and each time the state changes. `ralphy doctor` shows `no-chat` and
  `unreadable` as a warning with `ralphy telegram setup`; no bot at all is a
  choice, not a warning.
- **A3. The operator sees the state of the local fleet:** `ralphy doctor`
  prints this daemon's state with its reason and fix, and one line for each
  peer. Settings shows the same view, read only, with the command that sets
  the bot up. The page never sees a token.
- **A4. The main sends the run requests of a peer that has no bot.** A run
  sends its own message with the bot of its own machine, so a run on a peer
  without one reached no one. The peer's `?local=1` attention list says
  whether its machine has a bot (`own_bot`). When it says `false`, the main
  sends that peer's `run-waiting` and `run-finished` requests, under the
  same rules as a console's (two minutes, the operator not present). A peer
  with a bot, and an older peer that does not say, keep sending their own
  runs, so a request is still one message. A run of the main itself is
  never sent by the daemon: the run sends it at once. The field is added to
  the reply; the peer protocol version does not change.

Compliance: A1 by the tests of `telegram_state/legacy.rs` (a scratch store
never takes the old file; the operator's store takes it owner-only and keeps
its own) and `disable_removes_both_configs`; A2 by the reason tests of
`telegram_state.rs` and `routes/api_telegram`; A3 by the doctor tests and
`ui-tests/wb-telegram-status.test.mjs` (now `wb-telegram-setup.test.mjs`); A4 by
`attention/telegram/peer_run_tests.rs` and
`silent_consoles_and_runs_send_nothing`.

## Amendment 2026-11-07 — D14: Settings sets up the bot of the main daemon

Decided by Paulo on 2026-11-07. The read-only Settings view of A3 showed
each peer, and no way to set the bot up. The operator wants to set up the
bot of the main daemon from the page, and does not need to see the peers:
they reach the operator through the main.

- **B1. Settings, Telegram sets up the bot of the daemon the page talks
  to**, in the steps of `ralphy telegram setup`: the operator pastes the
  token and saves it; the daemon checks it with `getMe` and keeps it in
  `<store>/telegram.toml`; the operator sends `/start` to the bot and
  clicks "Find my chat", and the daemon reads the chat from `getUpdates`.
  "Send a test message" and "Remove the bot" do what `ralphy telegram test`
  and `ralphy telegram disable` do. The page shows the bot's name, the chat
  and the state; it never reads the token back (ADR-0072, amendment of
  2026-11-07).
- **B2. The routes:** `GET /api/telegram/bot` (the state, the bot's name and
  the chat), `POST /api/telegram/bot {"token"}`, `DELETE /api/telegram/bot`,
  `POST /api/telegram/chat` and `POST /api/telegram/test`. They are behind
  the guard of every route. A token is refused on a request that may have
  crossed a network in clear text (`request_may_carry_a_secret`). A new
  token clears the chat; the same token keeps it.
- **B3. The peers leave Settings.** `ralphy doctor` still prints one line
  for each peer, and `GET /api/telegram` still serves the joined view. A3
  holds for `ralphy doctor` only.
- **B4. One writer.** The CLI and the daemon write and remove the file with
  the same functions of `telegram_state`, owner-only.

Compliance: B1 and B2 by `routes/api_telegram/bot_tests.rs` and
`ui-tests/wb-telegram-setup.test.mjs`; B4 by `the_saved_config_is_owner_only`
and `disable_removes_both_configs`, which move to `telegram_state`.

## Amendment (2026-11-15): a silent console's request can be dismissed

D12 said that a silent console cannot be dismissed. A silent console is not
an agent that waits: it is a warning that Ralphy cannot see the agent, and
it lasts for the console's whole life when the hooks never work. The
operator (Paulo, 2026-11-15) asked that a click on its row show the console
and end the request.

- A silent console's request is dismissable. Its id is
  `silent:<session id>`, not `console:<session id>`, so its dismissal does
  not hide a later `waiting` of the same console.
- A click on its row shows the console and dismisses it, as for a "tell me
  when it is done" request. The row also has "Dismiss".
- The warning dot on the console stays: only the request ends.
- D11's row for a silent console gains "or the operator dismisses it". A
  `waiting` still cannot be dismissed.

## Amendment (2026-12-09): Copilot consoles report their state

The Consequences said Copilot could follow with a plugin folder. The
operator (Paulo, 2026-12-09) asked for the working icon on Copilot consoles.
Measured on Copilot CLI 1.0.124: `--plugin-dir` loads a folder with
`plugin.json` and the `hooks.json` it names, and the events and payloads
have Claude's names (`hook_event_name`, `session_id`, `tool_name`,
`tool_use_id`).

- The daemon writes a plugin folder per console,
  `<store>/sessions/<id>.copilot-plugin`, and launches Copilot with
  `--plugin-dir <folder>` and `RALPHY_STATUS_FILE`. Each hook runs
  `ralphy hook status copilot`, which prints `{}`. The operator's own
  plugins and hooks still load. The folder goes with the session.
- The hooks are `SessionStart`, `UserPromptSubmit`, `PostToolUse`,
  `PostToolUseFailure`, `Notification` and `Stop`. `PreToolUse` and
  `PermissionRequest` are not registered: Copilot denies the tool when
  either hook fails, and a state hook must never block the agent.
- The map: `SessionStart` is a session boundary, `UserPromptSubmit` starts a
  turn, `Notification` with `permission_prompt` or `elicitation_dialog`
  waits, `PostToolUse` and `PostToolUseFailure` end that wait, and `Stop`
  ends the turn. Copilot sends nothing on a grant, so the operator's input
  ends a permission wait, as for Codex (D7.5). A subagent has its own
  `session_id`, so its `Stop` does not end the lead's turn (D7.1).
- The silence clock does not apply to Copilot: when it sends its first
  event in an interactive console was not measured.
- `ralphy doctor` checks the Copilot hook command, as for Codex.

Not measured: the `Notification` payload of a permission prompt (taken from
the 1.0.91 row above), and whether a shell is found where PowerShell is
missing (ADR-0101).

Compliance: `agent_state/copilot.rs` tests the map and the plugin files;
`session/spec/tests/copilot_plugin.rs` the launch.

## Amendment (2026-12-14): a background task keeps the console `working`

The operator (Paulo, 2026-12-14) saw a Claude console shown as `done` while
a subagent it had started in the background worked for minutes. The console
itself said "Waiting for 1 background agent to finish". The operator asked
that the console show that the agent still works, and how many subagents
run.

The cause is in the fold. A vendor ends the lead's turn (`Stop`) as soon as
the lead starts a subagent in the background, and the fold makes that
`done`. Every later line of the subagent has an `agent_id`, so by D7.1 it
never sets the state. The same happens with a shell command the agent
starts in the background.

Measured on 2026-12-14, on Windows 11, with a recorder as the hook command
or plugin. The Claude row also uses the 423 status files of the operator's
own store.

| Vendor | Version | What the vendor says about a background task | When it ends |
| --- | --- | --- | --- |
| Claude Code | 2.1.347 | `Stop` has `background_tasks`: one entry per task that runs, with `id`, `type` (`subagent` or `shell`), `status`, `description` | the vendor starts a new turn by itself; its `Stop` has `background_tasks: []` |
| `agy` | 1.5.27 | `Stop` has `fullyIdle: false`; no count | the `PostToolUse` of the background command comes after `Stop`, then a new turn; its `Stop` has `fullyIdle: true` |
| Copilot CLI | 1.0.126 | a background subagent: `SubagentStart` and `SubagentStop`, both with `agent_id`; `SubagentStart` has no `hook_event_name`. A background shell: only the text of its `PostToolUse` result; `Stop` has no field | a subagent: `SubagentStop`. A shell: a `Notification` with `shell_completed`, then a new turn |
| OpenCode | 2.3.2 | a background subagent is a child session (`parentID`): `session.execution.started` | the child's `session.execution.succeeded`, then a new turn of the lead |
| Codex CLI | 0.177.4 | a subagent (`spawn_agent`, feature `multi_agent`): `SubagentStart` with `agent_id`; `Stop` has no field. A background shell is a detached process that Codex does not track | not measured: `codex exec` ended the subagent with the lead's `Stop` |

Three facts decide the rules:

- **A count of start and stop events is not safe for Claude.** In the 423
  files, 899 `SubagentStop` lines came from the vendor's own internal agents,
  about 2 s after each `Stop`, with no tool line before them. Some subagents
  ended with the tool `SubagentHandback` and sent no `SubagentStop`. Two
  subagents sent no end line at all. A count would stay above zero forever.
- **The list on Claude's `Stop` corrects itself.** Each `Stop` says what
  runs at that moment, so a wrong value lasts only until the next `Stop`.
- **Claude, `agy`, Copilot and OpenCode start a new turn by themselves when
  the task ends** (a completion message to the lead), so the lead sends a
  new turn end. For Codex this is not measured.

Decisions:

- **E1. A background task** is a subagent or a shell command that the
  vendor reports as still running after the lead's turn ended. A shell one
  is also a **work process** (ADR-0088), but the vendor reports it; Ralphy
  does not look at the process tree here.
- **E2. The status line keeps the background tasks of a turn end:**
  `background`, the number of tasks, and `background_subagents`, the number
  of subagents among them, when the vendor gives a count (Claude). For a
  vendor that gives only "still busy" (`agy`), `background` is `null` and
  `background_busy` is `true`. A `Stop` without the field writes neither.
  This extends D8.
- **E3. D7.7, a new fold rule: a turn end with a background task is
  `working`, not `done`.** The detail is the count, for example "1 subagent"
  or "1 subagent, 1 shell"; with no count, "background task". The next turn
  end decides again. The "tell me when it is done" mark (D11) fires only at a
  `done`, so it now fires when the background tasks end too, which is what
  the operator waits for.
- **E4. A vendor with start and end events (Copilot, OpenCode, Codex) is
  folded from those events,** by `agent_id` or child session: a subagent is
  open from its start line to its end line, and a session boundary closes
  all of them. When the last one ends after the lead's turn ended and no new
  turn started, the state is `done`, so the rule does not depend on the
  vendor starting a new turn. A subagent that never sends its end line keeps the console
  `working` until ADR-0059 §6 ages it into `unknown`, as for D7.6. Copilot
  needs the event name from its hook command, because `SubagentStart` does
  not carry it. A Copilot background shell gives no structured start event,
  so it is not counted.
- **E5. The ADE shows the count on the console row,** next to the working
  sign, from the agent block of `/api/sessions`. The design system gets the
  sign first (AGENTS.md).
- **E6. A Codex background shell is not a background task.** Codex starts
  it as a detached process and does not report it, so only ADR-0088 sees it,
  as a work process. Codex registers `SubagentStart` and `SubagentStop` for
  E4.

Not measured: the end of a Codex subagent in an interactive console, and
whether Codex then starts a new turn; a background shell in OpenCode; whether a subagent of
`agy` (`browser_subagent`, the `swarm` skills that D13 of ADR-0086 turns
off) reports itself; the payload of Claude's internal agents in an
interactive console. The Claude row was measured with `claude -p`; the
console in the operator's report shows the same `Stop` sequence.

Compliance: E2 and E3 by new rows in each vendor's shared mapping fixture
(a `Stop` with background tasks, then the `Stop` that clears them); E4 by
the same fixtures for Copilot and OpenCode; E5 by a UI test of the console
row.

## Amendment (2026-12-20): a failed turn ends the `working`, and a usage limit says so

The operator (Paulo, 2026-12-20) saw a Codex console shown as `working` for
43 minutes after Codex had stopped at its usage limit, and asked for the clock of
the plan quota on that row.

The cause is the hook set. A vendor sends no `Stop` for a turn that an error
ended, so the fold keeps the last `working` until ADR-0059 §6 ages it into
`unknown`.

| Vendor | Version | What it sends when a usage limit ends a turn | Source |
| --- | --- | --- | --- |
| Codex CLI | 0.179.0 | `PostModelRequest` with `status: "failed"` and the error text, which names the reset time. Then nothing: no `Stop` | measured on 2026-12-20 with `codex exec`, at a real limit |
| Claude Code | 2.1.353 | `StopFailure` in place of `Stop`, with `error: "rate_limit"` and the message in `last_assistant_message` | the vendor's hooks reference; not measured |
| Copilot CLI | 1.0.129 | `ErrorOccurred` with `error_context: "model_call"` and `quota_exceeded` in `error.message`. Then nothing: no `Stop` | measured on 2026-12-20 at a real limit, run and console |
| OpenCode | 2.3.2 | `session.execution.failed` with `error.type: "provider.quota"` and the message. A `provider.rate-limit` is tried again and ends nothing | measured on 2026-12-20 with a local provider that answers 429 |
| `agy` | 1.5.32 | `Stop` with `terminationReason: "ERROR"` and the text in `error` | the vendor's hooks reference; the text of a limit is from a run (ADR-0086). Not seen in a console |
| Cursor CLI | 2026.12.15 | `stop` with `status: "error"` and no text | measured on 2026-12-20 at a real limit, with `--plugin-dir` |
| Kimi Code | 0.29.0 | `StopFailure` in place of `Stop`, with `error_type` and `error_message`. A 429 comes after Kimi's own retries, as `APIProviderRateLimitError` | measured on 2026-12-20 with a local provider that answers 429 |

Codex 0.175.0 and later refuse to start when a `-c hooks.<Event>` names an
event they do not know. Codex 0.173.0, 0.175.0, 0.177.4 and 0.179.0 all start
with `PostModelRequest`.

Since 2027-01-01 Grok Build has the place of Cursor (ADR-0114 D13). Version
2.0.31 sends `StopFailure` in place of `Stop`, with the text in `errorDetails`
(measured at a real limit), and the reset comes in a second line.

Decisions:

- **F1. A new fold rule: a failed turn is `done`.** Its cause is `limit` or
  `error`. D1 keeps its four values. For Claude, `StopFailure` gives both. For
  OpenCode, the plugin reads the error type; for `agy` and Kimi, the hook
  reads the error. For Codex and Copilot, only a failed request at the usage
  limit ends the turn, because they send the request again after another
  error.
- **F2. The status line keeps why a turn failed:** `failure` is `limit` or
  `error`, and `resets_at` is the reset of the limit in UTC, when the text
  names it. The adapter that reads a limit for a run reads this text too, so
  the rule is in one place. The error text itself is not kept. This extends
  D8.
- **F3. The agent block carries `stopped` and `resets_at`** on a `done`. A
  peer or a page that does not know them shows a plain `done`.
- **F4. The Consoles view shows a clock in place of the dot** while the limit
  lasts: until `resets_at`, or until the next turn when no reset is known.
- **F5. A failed turn is not a turn end for D11.** It opens no request and
  does not fire the "tell me when it is done" mark.

Rejected: to infer the limit from a quota reading (ADR-0098) at 100 %. A
reading is up to 15 minutes old, and an agent may still run a long command.

Known limits: a Codex turn that ends on another error still shows `working`
until §6 ages it; the same holds for Copilot. OpenCode, Copilot and Kimi get
no reset time: the text of OpenCode is not trusted (ADR-0005 D9a), and the
other two name none. OpenCode 1.x sends its usual end of turn.

Cursor still has no state source (D3), so it has no clock. It loads hooks
from `--plugin-dir`, but it runs `beforeSubmitPrompt` and `stop` only when
the user's or the project's own `hooks.json` has a hook for that event. With
no such file, only `sessionStart` ran (2026.12.15). A state from that would
stay at its first value.

- **F6. A Kimi console runs in a home Ralphy owns, with its own sign-in.**
  This decides the case D3 left open. Kimi reads hooks only from
  `<KIMI_CODE_HOME>/config.toml`, and no flag or variable adds one. Before
  each Kimi console, the daemon writes the status hooks into
  `<Ralphy data folder>/kimi-home/config.toml` and gives that folder as
  `KIMI_CODE_HOME`. It replaces only its own hooks and keeps every other key
  and comment, because Kimi writes its models there at the sign-in. One launch
  at a time writes the file, through a file next to it and a rename. On
  Windows the hook runs `"<ralphy.exe>" hook status kimi`, measured from a
  path with a space. It also writes
  `.skip-migration-from-kimi-cli`, so Kimi does not offer to import the
  data of the old `kimi-cli`. The operator signs in one time with `/login`;
  until then the console's first line says so. Kimi writes the credentials
  into that folder itself, as it does in its own home: Ralphy reads only
  whether `credentials/` has a file, never a file's content. The usage scan
  reads the sessions of both homes. A run keeps the operator's own home.

  The Kimi map, measured on 0.29.0: `PermissionRequest` is a wait and comes
  only when a human is asked (none with `--yolo`); `PermissionResult` ends
  it; `PreToolUse` of `AskUserQuestion` is a question; `Interrupt` is the
  Esc. A subagent sends `Stop` with the session id of the lead and nothing
  that names it, between the `PreToolUse` and the `PostToolUse` of the
  lead's `Agent` call. So a `Stop` or `StopFailure` while an `Agent` or
  `AgentSwarm` call runs is the subagent's, and the daemon drops it.
  `SubagentStart` and `SubagentStop` carry no id and are not registered.
  Kimi asks no permission for an `Agent` call; a tool the operator refuses
  ends with `PostToolUseFailure`, which closes the call too.
  Known limit: a subagent that runs in the background sends its `Stop` after
  the lead's tool call ended, so the console can show `done` early.

Compliance: F1 by rows in the shared mapping fixtures of Claude, Codex, OpenCode and `agy`; F2
by `hook/failure/tests.rs` and `opencode-state-plugin.test.mjs`; F3 and F5 by the manager test
`agent_state/stopped.rs`; F4 by `wb-consoles-view-state.test.mjs`; F6 by
`ralphy-proc-util/src/kimi/tests.rs`, `agent_state/kimi.rs` and
`session/spec/kimi.rs`.

## Amendment (2026-12-29): every request can be cleared

D12 said that a live source cannot be dismissed. Since then the list got
requests about vaults, the cloud, the machine and the secrets, and 11 of the
17 kinds could not leave it. The operator (Paulo, 2026-12-29) read them as
messages that do not go away, and asked for a list that can be cleared, as in
any other product.

- **Every request can be dismissed**, a `waiting` too. The button of a row is
  "Clear", and "Clear all" dismisses each request of the list.
- **A dismissal holds for one occurrence.** The line in the store also has the
  `since` of the request. When the source ends and starts again, its request
  has a new `since` and is listed again. A daemon that restarts finds a
  problem of the machine, of a secret or of a send again, so its request is
  listed again too. The kinds that could be dismissed before are not changed:
  their dismissal is by id.
- **Only the request ends.** The dot of a console that waits stays, a
  `waiting` agent still blocks hibernation (D17), and a dismissed request is
  not sent to Telegram (D14).
- **A row has two lines of text at most**, and names the computer. A click on
  a row with no other action shows the whole text.
- **The list does not say that a peer did not answer.** The Projects panel
  shows it. The last requests of that peer stay, and "Clear" on one of them
  hides it on this page until the peer answers.
- An older peer still refuses to dismiss a live request (409). Its row has no
  button, because the peer sends `dismissable: false`.
