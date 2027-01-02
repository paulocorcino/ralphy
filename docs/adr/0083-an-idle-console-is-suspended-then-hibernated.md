# An idle console is suspended, then hibernated

Status: proposed
Kind: structural
Protects: responsiveness, recoverability; constraints portability, security

Amended by ADR-0114 (proposed: Grok Build replaces Cursor and can continue:
Ralphy chooses the id with `--session-id`).

Amended by ADR-0085 (proposed: a `waiting` agent blocks hibernation, not suspension).
Amended by ADR-0112 (proposed: Ralphy gets a database of its own for work items; the custody
record stays a file, and the CLI reads the root process of a console from it).
Amended by ADR-0107 (proposed: the memory trigger of D10, as changed on
2026-11-16, reads the memory state of ADR-0107 D9 and keeps its own limits).
Amended by ADR-0088 (proposed: the process registry, one container per console, replaces D4
and the process part of D6). Amendment of 2026-11-15 below: hibernation first, as a policy over it.
Amendment of 2026-11-16 below: a state that is not known blocks; hibernation is an operation with steps.
Amendment of 2026-12-17 below: the custody record keeps the root in every mode.
Amendment of 2026-12-20 below: a console is active or inactive, and there is no Suspended. It wins over
every earlier text on states, names and actions.
Amendment of 2026-12-23 below: Always on is for agent consoles only, and the gear is gone.
Amendment of 2026-12-23 (2) below: the idle-time trigger, and it comes before the memory trigger.
Amendment of 2026-12-23 (3) below: the operator deactivates every idle console together.
Amendment of 2026-12-24 below: the page says less about the automatic sleep.
Amendment of 2026-12-28 below: the daemon also starts the consoles that were active when it stopped.
Amendment of 2026-12-28 (2) below: a peer keeps the consoles of the desk of another daemon.
Amendment of 2026-12-30 below: a peer starts the consoles of the desk of another daemon.

Amends ADR-0051 (an **ADE session** has a state besides live and gone),
ADR-0050 (the page no longer relaunches a free console when it loads; the
daemon starts consoles, through a queue) and ADR-0072 D13 (undocumented OS
calls).

## Context

An operator keeps many **ADE sessions** open, and most of them sit idle
for hours. Each one holds memory: an OpenCode console measured 659 MB of
working set and 1 188 MB of private memory (Windows 11, 2026-10-24). High
memory in use is the operator's problem, not CPU.

Measured on that console the same day, with nobody using it: a working-set
trim of the live process (`EmptyWorkingSet`) took the working set from 659 MB
to 0, then it came back to 307 MB after 10 minutes and to 728 MB after 30
minutes, and private memory grew to 1 453 MB. A trim of a running process does
not hold, because the runtime's own timers and garbage collector touch the
heap again. Android uses the same order for the same reason: collect, freeze,
then compact.

What the platforms offer (web research of 2026-10-24, sources in the track's
notes):

- Windows has no documented call that suspends a process. `NtSuspendProcess`
  and the job-object freeze leave the processes suspended for good if the
  process that suspended them dies. A process state-change object
  (`NtCreateProcessStateChange`, Windows 11) resumes the process when its
  handle closes. A spike on 2026-10-24 (Windows 11 26300, a scratch child
  process) confirmed it: the child stopped while suspended, ran again when the
  handle was closed, and ran again when the process holding the handle ended
  without closing it. The call failed with `STATUS_ACCESS_DENIED` on a handle
  with `PROCESS_SUSPEND_RESUME | PROCESS_QUERY_INFORMATION` and succeeded with
  full access; the minimum right is not measured yet.
- Linux has the cgroup v2 freezer (`cgroup.freeze`), which no process can see,
  but only with a cgroup the daemon owns. `SIGSTOP` is always there, but a
  shell that leads the terminal sees its job stop and takes the terminal back.
  An unprivileged process cannot page out another one, and with no swap the
  heap cannot leave memory at all.
- macOS offers `SIGSTOP` only; `task_suspend` needs the task port. The memory
  compressor handles idle pages by itself.
- On WSL, memory freed inside the VM goes back to Windows only with
  `autoMemoryReclaim`, which is off by default.

Agent CLIs keep their conversation on disk and can open it again. What each
interactive CLI offers, read from its `--help` on 2026-10-24 (Windows 11):

| Agent | Version | Choose the id at launch | Resume one session by id |
| --- | --- | --- | --- |
| Claude Code | installed | `--session-id <uuid>` | `--resume <id>` |
| Copilot CLI | 1.0.91 | `--session-id <uuid>` (sets it for a new session) | the same `--session-id`, or `--resume <id>` |
| Gemini CLI | 0.63.0 | `--session-id <uuid>` | `--resume` takes `latest` or a list index; a UUID is not documented |
| OpenCode | 1.19.0 | no | `-s, --session <id>` |
| Codex CLI | 0.160.0 | no | `codex resume <uuid or session name>` |
| Kimi CLI | 0.29.0 | no | `-S, --session <id>` |
| Cursor agent | 2026.08.31 | a v4 UUID that Ralphy makes, passed with `--resume` (the CLI accepts an id that never existed; measured headless only) | `--resume <chatId>` |

So Ralphy knows the id before launch for Claude, Copilot and Cursor. Gemini can take a chosen
id, but resuming it by that id needs a live check: a list index changes when
sessions are added or deleted. OpenCode, Codex and Kimi need the id to be found
after launch, by listing sessions.

The daemon today has no state on a session: it is in the map or gone
(`session/manager.rs`). It keeps no time of the last input. Every write and
resize goes through `ManagedSession::write` and
`ManagedSession::resize` (`session/manager.rs`). Sessions do not survive the daemon. The
page, not the daemon, relaunches a console (`wb-desk-folds.ts`
`reconcileDesk`). The screen emulator already produces the answer to a
cursor-position query and drops it (the `Event::PtyWrite` arm of
`session/screen.rs`).

## Decision

**D1. The daemon owns the cycle.** The daemon decides that a console is idle,
suspends it, hibernates it and reactivates it. Each daemon acts only on the
processes it hosts: a peer acts on its own consoles with its own platform's
means. The page and the CLI only ask for a reactivation and show the state.

**D2. A console has two inactive states.** *Suspended*: its process tree is
stopped, then its working set is trimmed; it comes back in under a second.
*Hibernated*: its process tree is ended, its screen and its agent session id
are kept, and the daemon relaunches the agent with its resume flag when the
console is reactivated. There is no trim-only state: it does not hold, it does
not exist on macOS, and it needs swap on Linux.

**D3. A console is idle when its activity clock passes the limit and no
blocker holds.** These reset the clock: input written to the PTY; a process
created or ended in the tree; the tree's CPU over a limit in a minute; the
tree's I/O over a limit in a minute. These block while they are true: the
agent is in a turn (agent state); a listening socket of the tree accepted a
connection in the window; the console is **Always on**. Being shown on a
screen is not activity. A long-lived child, such as an MCP server, is not
activity; only a change of the tree is. Every doubt counts as activity. The
CPU and I/O limits are internal values, tuned by measurement.

**D4. The evidence costs Ralphy nothing.** The daemon reads the process
table, CPU times, I/O counters and sockets from the operating system once a
minute, for all consoles in one pass. The only fact it adds is the time of the
last input, stored on the write path that already runs. It does not compare
screens: output to the PTY already shows as CPU and as I/O.

**D5. Each platform suspends with its safest means, and where only an unsafe
means exists, there is no Suspended.** Windows: a process state-change object
for each process of the tree, its handles held by the daemon; conhost is not
in the tree. Windows without that call: no Suspended. Linux: `cgroup.freeze`
when the daemon has a delegated cgroup, otherwise `SIGSTOP` to the process
group, and only when the agent CLI leads the terminal session with no shell
in between. macOS: `SIGSTOP`, with the same rule. After it suspends, the
daemon reads the tree again; a new process means it resumes all of them and
gives up. Just before it suspends or hibernates, it checks the evidence again.
The daemon never suspends a process that is not in its custody record (D6).

**D6. The daemon keeps a custody record of every console it hosts.** The
record is a file under `~/.ralphy/`, written atomically (a temporary file,
then a rename), on events that already happen: spawn, change of state, end.
For each console it holds every process of the tree as PID, creation time and
executable; the state; the suspend means; and, when known, the agent session
id with the repo, the checkout and the agent. A Hibernated console's screen is
a file of its own beside it. The daemon has no database for this. When the
daemon ends normally (a restart, an update, a shutdown of the machine), it
first saves every console's screen and marks every console of an agent with
a chosen session id as Hibernated; then it ends the trees. On start, the
daemon reads the record: an entry whose process is gone is dropped; a
process that is alive and matches all three values has its tree ended,
because an orphan has no terminal left to attach. Then every console comes
back as D13 says. A recovery is always an end and a resume. After a crash,
no screen was saved for a console that was not already Hibernated, so it
comes back as a **placeholder**.

**D7. Only an agent whose session id Ralphy chooses at launch can be
Hibernated.** Whether an agent accepts a chosen id and resumes it is a
capability of the daemon's `session::Agent` (an entry of the ADR-0040
inventory). It is turned on for an agent only after a live check of that
agent's interactive CLI. An agent whose id must be found after launch stops at
Suspended, because a sibling console in the same repo could take the wrong
conversation. A **free console** is never Hibernated. Text typed in the prompt
and not sent is lost when a console is Hibernated.

**D8. A click in the console reactivates it.** An inactive console shows its
last screen under a grey, translucent veil, with no cursor, no button and no
fixed text; a short hint shows on hover. A click in the console body, or a key
from the writer, reactivates it. Moving or resizing the window does not. A
resize does not reactivate: the operating system keeps the event (in conhost
on Windows, as a pending `SIGWINCH` on Unix) and delivers it on resume. A
watcher's keys stay dropped. For a Suspended console the click also does its
normal job and the key is delivered after the resume. For a Hibernated
console the click and the key only start the relaunch, and the veil stays
until the agent draws. `ralphy console reactivate <name>` does the same from
the CLI. Each change of state writes one line to the daemon log: the
evidence, who asked, and from where.

**D9. When no page is attached, the daemon answers the terminal's queries of
a relaunched agent.** On Windows a new child waits for the answer to a
cursor-position query. The daemon forwards its screen emulator's answer to
the PTY only while no client holds the **writer slot**, so the agent never
gets two answers.

**D10. The operator opts out per console, and the whole feature is opt-in.**
Each console has a small gear in its title bar that opens a menu: the home of
per-console settings. It holds **Always on** and the Restart action, which
leaves the title bar. Always on means "this console must always run": it is
never suspended nor hibernated, and the daemon starts it by itself when the
daemon starts (D13). It is off by default for every console. It is stored on
the desk record, like `locked`, and travels to a peer with the launch and
with each change. The daemon settings section "Consoles" holds: suspend idle
consoles (off by default), suspend after (2 hours), hibernate after (24
hours), include free consoles (off: free consoles are not suspended unless
this is on). These settings are per daemon.

**D11. A WSL free console is never suspended or hibernated.** It is a
`wsl.exe` process on the Windows host, and stopping it does not stop the
Linux processes inside. Its menu shows Always on checked and disabled, with a
hint. A peer with no swap says that suspending saves little memory there, and
the Windows daemon says so when `.wslconfig` has no `autoMemoryReclaim`.
Ralphy never changes the WSL configuration.

**D12. Every console start goes through one queue in the daemon.** A
relaunch, the reactivation of a Hibernated console, a click on a
placeholder, and an Always on console at daemon start all wait in one
queue. At most two consoles start at the same time; the number is an
internal value, tuned by measurement. The console the operator clicked goes
first, then the consoles shown on a screen, then the rest. A console that
waits shows its screen, or its placeholder, under the veil with a short
"Starting…" hint.

**D13. After the daemon starts, nothing starts without a click, except an
Always on console.** Every console comes back as its last saved screen under
the veil (a placeholder when no screen was saved). The hint says what a click
does. For an agent that resumes (D7), it continues the conversation the
screen shows. For any other console, it starts a new session, so the veil is
stronger and the hint says the session ended. The daemon starts each Always
on console by itself, through the queue, with no page open. The page no
longer starts a console when it loads, and the per-browser setting "Relaunch
agent consoles on load" is removed.

## Consequences

- A session gains a state beside live and gone. The pump's exit poll,
  `close`, the end reasons the page reads, and the session list sent to peers
  must all know it. New fields in the peer session list are `serde(default)`;
  the peer messages for a click and for Always on raise
  `PEER_PROTOCOL_VERSION`.
- The daemon, not the page, starts consoles after a daemon start. Today the
  page relaunches every free console when it loads, all at the same time,
  and every agent console too when "Relaunch agent consoles on load" is on
  (`wb-desk-folds.ts` `reconcileDesk`, `wb-desk-restore.ts`); each open
  browser does it on its own. On 2026-10-03 two pages that loaded 4 seconds
  apart started 8 shells for 4 records (ADR-0050, amendment of 2026-10-04).
  D12 and D13 end both: one owner, one queue, and a click for each console
  that is not Always on.
- A free console no longer comes back running by itself. An operator who
  wants a shell or a server back at once marks it Always on.
- The first click on a console after a daemon start takes a few seconds:
  the agent starts and loads its conversation. That is the price of not
  starting ten agents at once.
- D6 gives something beyond memory: after a crash, an update or a reboot, a
  console of an agent with a chosen session id comes back with its
  conversation.
- The Windows means is an undocumented `ntdll` call. A Windows release that
  removes it turns Suspended off; it cannot leave a process stopped.
- A spinner that burns CPU keeps its console active for good. That is the
  safe side of D3.

## Considered options

- **Trim only, with the process running.** Measured: the memory comes back
  within 30 minutes. Rejected (D2).
- **`NtSuspendProcess` or a job-object freeze on Windows.** If the daemon
  dies, the tree stays stopped and holds its memory with nobody to resume
  it. Rejected (D5).
- **Find the agent session id after launch, for every agent.** Two consoles
  in one repo can take each other's conversation, and the listing formats
  change between releases. Rejected for Hibernated (D7).
- **Compare screens to detect activity.** It costs work on every console and
  a spinner defeats it. CPU and I/O already show output (D4).
- **A SQLite store for the custody record.** Ralphy has no database of its
  own (`rusqlite` only reads the agents' databases), the record is tens of
  entries, and a database is a new kind of store. Reopen only if history and
  queries become a goal.
- **Keep "Relaunch agent consoles on load".** It is per browser, it turns
  every agent console on or off at once, and every open browser acts on it
  by itself. Always on is per console, kept by the daemon, and acted on
  once (D13).
- **A placeholder, not the old screen, for a console that cannot resume.**
  The screen shows where the operator was, which a placeholder does not. The
  stronger veil and the hint keep it from promising a conversation that is
  gone (D13).
- **Adopt the orphans after a daemon restart.** Their terminal ended with the
  daemon; there is nothing to attach to (D6).

## Compliance

- D1: not checked by code: manual, reviewed in the PR.
- D2: not checked by code: manual, reviewed in the PR.
- D3: not checked by code: behavior, pinned by the tests of the idle rule.
- D4: not checked by code: manual, reviewed in the PR.
- D5: not checked by code: needs each platform; the rule "never suspend a
  process outside the custody record" is pinned by a test of the suspend
  entry point.
- D6: not checked by code: behavior, pinned by the tests of the start-up
  pass.
- D7: not checked by code: needs a live agent CLI.
- D8: not checked by code: manual, reviewed in the PR.
- D9: not checked by code: manual, reviewed in the PR.
- D10: not checked by code: manual, reviewed in the PR.
- D11: not checked by code: manual, reviewed in the PR.
- D12: not checked by code: behavior, pinned by a test of the queue limit;
  every spawn site going through the queue is reviewed in the PR.
- D13: not checked by code: behavior, pinned by the tests of the page's
  restore fold (no start on load) and of the daemon start-up pass.

Open before the build: the minimum handle right for the Windows state-change
object; whether Gemini resumes a session by the id it was given; whether a launch gate per repo and agent
makes finding the id after launch safe enough for OpenCode, Codex and Kimi;
the CPU and I/O limits, from the observe-only slice.

## Amendment 2026-11-15 — hibernation first, as a policy over the process registry

Changes D2, D3, D4, D5, D6, D7, D8, D10, D11 and the list "Open before the
build"; adds D14 to D18. The rules not named here stay. The research behind
it:
[supervision](../research/idle-console-supervision-research-2026-11-15.md),
[Chromium](../research/chromium-process-management-research-2026-11-15.md),
[checkpoint](../research/process-checkpoint-restore-research-2026-11-15.md).
A review by the team on the same day moved Hibernated before Suspended.

**The use case.** An operator keeps about 50 agent consoles in the
ADE. They do not all start when the ADE opens; the operator
reactivates each one when needed. Over a week, the consoles in use pile up,
and many sit unused for days while they still hold memory. The machine has
little memory. Today the only way to get memory back is to close a console,
which loses it: the operator must create it again and find the conversation.
So the operator needs to see every console's state, memory and processes
(ADR-0088 D10); to make many consoles inactive at once, by hand, and to let
the daemon do it when memory is short, never while a console works; and to
reactivate one with a click, on the same conversation.

**What was measured on 2026-11-15** (Windows 11, WSL2 with systemd 249):

- On Windows, a trim of a frozen Node process took its working set from
  839 MB to 0 in 65 ms, and its 822 MB of commit stayed charged. This machine
  used 59 GB of a 76 GB commit limit. Only an ended process gives commit back.
- On Linux, writing to `memory.reclaim` of a frozen user-owned cgroup moved
  500 MB to swap in 0.5 s, with no privilege. The old sentence "an
  unprivileged process cannot page out another one" holds only for
  `process_madvise`.
- No tool can save a running agent CLI and restore it. Windows has none for a
  plain process. CRIU in WSL is stopped by the seccomp filter on every process
  and by the `io_uring` ring that Node opens. DMTCP aborts at start for Node
  22, Node 24 and Claude Code.

**D2, changed: Hibernated comes first.** Hibernated needs no undocumented
call, works the same on the three systems, gives back both memory and
commit, and survives a daemon restart. Suspended keeps commit, needs an
undocumented call on Windows and a delegated cgroup on Linux, and may break
the agent's connections (D14). The work is cut in three slices:

1. **Slice 1:** the process registry and its view (ADR-0088), and a manual
   **Deactivate** of one or many consoles (D8). Deactivate hibernates.
2. **Slice 2:** the memory trigger (D10). It hibernates.
3. **Slice 3:** Suspended, built only if the measurements of slices 1 and 2
   show that a fast return, or the agents that cannot hibernate, are worth its
   risk. Until then, D5 and D14 describe a state that does not exist.

There is no third state (D16).

**D3, changed.** A console is idle when its activity clock passes the limit
and no **idle blocker** holds. Activity is input written to the PTY, a
process that entered or left the container, or the container's CPU or I/O
over a limit in a minute (ADR-0088 D6). The blockers are one closed enum.
Each console has two sets of them, one for suspension (slice 3) and one for
hibernation:

| Blocker | Blocks Suspended | Blocks Hibernated |
| --- | --- | --- |
| `always_on` | yes | yes |
| `agent_working` (in a turn) | yes | yes |
| `agent_waiting` (ADR-0085 D17) | no | yes |
| `agent_state_unknown` (no turn source, D7) | yes | yes |
| `recent_input` | yes | yes |
| `tree_changed` | yes | yes |
| `cpu_or_io_active` | yes | yes |
| `socket_accepted` | yes | yes |
| `work_process_running` (ADR-0088 D7) | yes | yes |
| `no_container` (`process-group` mode) | yes | no |
| `no_resume` (no known session id, D7) | no | yes |
| `no_suspend_means` (the freeze call failed) | yes | no |
| `feature_off` | yes | yes |

The sets go to the console list, to `ralphy console show`, to the ADE
(a short hint in the gear menu, such as "Not deactivated: `npm run dev` is
still running"), and to the log line of each decision.

**D4, replaced** by ADR-0088 D6: the evidence comes from the container's
counters, read only while the feature is on.

**D5, changed, for slice 3 only.** If Suspended is built, it exists only in
`job` and `cgroup` modes:

- Windows: the job freeze (`JobObjectFreezeInformation`, an undocumented
  `ntdll` call) on the console's job, which has `KILL_ON_JOB_CLOSE`, so the
  tree ends if the daemon dies. This holds if closing the job ends its frozen
  members at once; if not, one process state-change object per process, with
  `PROCESS_SET_INFORMATION | PROCESS_SUSPEND_RESUME`. Then a trim, which frees
  memory but not commit.
- Linux: `cgroup.freeze`, a wait for `frozen 1`, then `memory.reclaim` when
  the system has swap.
- `process-group` mode: no Suspended.

If the call fails or is missing, that daemon turns Suspended off with
`no_suspend_means`. No path can leave a process stopped.

**D6, changed.** The custody record keeps, per console, the state, the agent
session id with the repo, the checkout and the agent, and the saved screen
beside it. PIDs are kept only in `process-group` mode (ADR-0088
Consequences). The rest of D6 stays. The amendment of 2026-12-17 replaces
the sentence about PIDs: the root is kept in every mode.

**D7, changed.** Only a console whose agent session id Ralphy knows for
certain can be Hibernated. Ralphy knows it when it chose the id at launch,
or when the agent reported it from inside the console through Ralphy's hook
or plugin (the `session_id` of the status line, ADR-0085 D8). The automatic
trigger acts only on an agent with a turn source; without one, the console
has `agent_state_unknown`, and only a manual Deactivate acts on it. Each
capability is turned on only after a live check of the agent's interactive
CLI. As of 2026-11-15:

| Agent | Turn source | Session id | Hibernated |
| --- | --- | --- | --- |
| Claude Code | hooks | chosen (`--session-id`) | yes |
| Copilot CLI | none | chosen (`--session-id`) | by hand only |
| Cursor agent | none | chosen (a UUID passed with `--resume`) | by hand only |
| Antigravity CLI | hooks | reported (ADR-0086 D18) | yes |
| OpenCode | plugin | reported by the plugin | after a live check of `-s <id>` |
| Codex CLI | hooks | reported by the hook | after a live check of `codex resume <id>` |
| Kimi CLI | none | unknown | no |

A launch gate that finds the id by listing sessions is not used. The Gemini
CLI is gone (ADR-0086).

**D8, changed: the operator deactivates consoles by hand, one or many.** The
gear menu, the process view and `ralphy console deactivate` make an agent
console Hibernated when D7 allows it. The process view sorts by idle time and
by memory and allows a multiple selection with "Deactivate selected". The CLI
takes one console or `--idle-for <duration>`, shows what it will do, and acts
with `--yes`. A manual deactivate ignores the activity clock. For one
console, another blocker is named and asks for confirmation. For many, a
console with a blocker is skipped and listed. It is not offered on a free
console. The CLI refuses the verbs that act when it runs inside a console
(the launcher sets `RALPHY_CONSOLE_ID`, ADR-0088 D9). This guards against an
agent's mistake, not against an agent that wants harm: an agent runs as the
same user and can end processes by itself (ADR-0072). The rest of D8 stays.

**D10, changed.** The feature stays opt-in per daemon, and Always on stays.
The blockers always win.

1. **The memory trigger (slice 2).** The daemon watches the system's memory:
   on Windows both the physical-memory signal
   (`CreateMemoryResourceNotification`) and the commit charge against its
   limit; on Linux PSI `memory.pressure`. While a limit holds, it hibernates
   idle consoles that D7 allows, the largest first and then the oldest. The
   limits, and the amount the operator expects to get back, are set from the
   observe-only data (D17) before slice 2 is built.
2. **The idle-time trigger is off by default.** When the operator turns it on,
   its limit is a setting, and choosing it is a choice. The break-even time
   `T_BE = B / (ΔM · v)` (rent-or-buy, Karlin et al., 1988) explains why a
   limit near it is reasonable, but `v`, the value of a gigabyte-hour, cannot
   be measured, so it gives no default. `B` holds the operator's wait and the
   risks: a resume that fails, text not sent, a broken connection.

The setting "include free consoles" is removed.

**D11, withdrawn.** The policy applies only to agent consoles. A free console
is never Suspended or Hibernated. It still has a container and a place in the
process view (ADR-0088), and Always on for it means only that the daemon
starts it when the daemon starts (D13).

**D14. After a resume from Suspended, the first network call may fail once**
(slice 3). A frozen agent cannot answer an HTTP/2 PING, so its server may
close an idle connection. Ralphy does not repair the agent's connections. An
agent that needs a manual step after a freeze would skip Suspended.

**D15. The idle-time limit can later follow measured idle periods.** When the
observe-only data has weeks of idle periods per console, a later amendment
may use the rule "act when the chance per hour that the operator returns
falls below the cost ratio".

**D16. Process checkpoint is not a state.** Ralphy does not save a running
agent and restore it (see the measurements above).

**D17. Measure before building.** Before slice 1 is built, an observe-only
pass over the operator's consoles records: the mix of agents, the private
memory and commit of each console, the share of consoles with long-lived
children, and the idle periods. Slice 2 is planned from these numbers.

**D18. A process that asks for breakaway leaves its console.** The console's
job allows breakaway on request (ADR-0088 D2), so `ralphy daemon restart` run
inside a console starts a daemon that outlives that console. Such a process
is not in the registry and is not deactivated with the console.

**Considered options, added.**

- **Checkpoint and restore of the process (CRIU, DMTCP, a VM snapshot).**
  Rejected by the measurements above. A whole VM per console is a new kind of
  product, and a restored process comes back on a new terminal with dead
  connections, which the agent's own resume handles better.
- **Suspended first.** It holds all the technical risk (an undocumented call,
  cgroup delegation, broken connections), it does not give commit back, and
  its own gain is a fast return and three agents. Hibernated first gives most
  of the memory with none of that risk.
- **A launch gate per repo and agent.** It finds the id by listing sessions,
  whose format changes between releases, and a mistake gives a console
  another console's conversation.
- **Fixed limits of 2 hours and 24 hours, or a default derived from
  `T_BE`.** Both are choices; `v` cannot be measured. The idle-time trigger is
  off by default instead.
- **Free consoles under the policy.** The operator's case is long-idle agent
  consoles; a WSL free console cannot be frozen from Windows at all.

**Compliance, added.**

- D2, 2026-11-15: not checked by code: manual, reviewed in the PR.
- D3, 2026-11-15: not checked by code: behavior, pinned by the tests of the
  blocker sets; the enum is matched exhaustively.
- D5, 2026-11-15: not checked by code: the freeze entry point takes a
  container (ADR-0088 D5), pinned by its test; the FFI module is reviewed in
  the PR.
- D7, 2026-11-15: not checked by code: needs a live agent CLI.
- D8, 2026-11-15: not checked by code: behavior, pinned by the tests of the
  selection and the refusal inside a console.
- D10, 2026-11-15: not checked by code: behavior, pinned by the tests of the
  trigger order.
- D14 to D18: not checked by code: manual, reviewed in the PR.

**Open before the build, replaced.** Measured on Windows 11 and WSL, and on
macOS when a Mac is at hand:

- for slice 1: the observe-only data of D17; a live check that OpenCode
  resumes the `session_id` its plugin reports, and Codex the one its hook
  reports; `ralphy daemon restart` run inside a console (D18); a shared daemon
  (sccache, Gradle, tsserver) started by one console and used by another;
- for slice 2: how often the memory signals fire with the usual load; the
  memory and commit each hibernation gives back, per agent; the time from a
  click to a usable prompt, per agent, and the share of resumes that fail;
- for slice 3, only if it is planned: whether closing a frozen
  `KILL_ON_JOB_CLOSE` job ends its members at once; the time from a click to
  the first echoed key, with the pages already written to disk; what each
  agent does with its first call after 10 minutes, 1 hour and 4 hours frozen;
  the CPU and I/O limits of D3.

## Amendment 2026-11-16 — a state that is not known blocks, and hibernation is an operation with steps

Changes D3, D6, D7, D8, D10 and D18 and two sentences of the amendment of
2026-11-15; adds D19 and D20. It comes from two independent reviews of
2026-11-16 and from ADR-0088's amendment of the same day. The rules not
named here stay.

**Two sentences, corrected.**

- "Only an ended process gives commit back" is too strong. A process can
  give back its own commit. No supervisor can do that for another process,
  so ending the tree is the means the daemon has.
- "No tool can save a running agent CLI" is more than was measured. In WSL,
  CRIU was stopped before it made an image, and DMTCP aborted. The research
  also records a report of CRIU restoring Node.js 24 on Fedora. D16 stays:
  no means was shown that is supported and works for the agents and the
  systems tested.

**D3, changed.**

- Until slice 3 is planned, a console has one set of blockers, the one for
  hibernation. The second set, `no_container` and `no_suspend_means` come
  with slice 3.
- `socket_accepted` is removed. The registry reads no socket (ADR-0088). A
  server that an agent left running is a work process.
- `agent_state_unknown` holds whenever the daemon cannot say what the agent
  does: the console has no turn source, the source is silent, no state has
  arrived yet, or the state is `unknown` because a `working` state grew old
  (ADR-0085). It always blocks the trigger. So a Claude console that the
  operator interrupted is not deactivated by the trigger; the operator
  deactivates it by hand. The survey counts these consoles.
- A state counts only for the run of the console that reported it.
- Three blockers are conditions that a confirmation cannot pass.
  `no_resume`: ending a console that cannot resume is End, not Deactivate.
  `always_on`: the operator turns Always on off first. A state of
  Deactivating or Starting (D19).
- `feature_off` turns off the triggers only. A manual Deactivate does not
  need the feature.
- The CPU and I/O limits are needed by slice 2, so they are measured before
  it, not with slice 3.

**D6, changed.** The sentence "an entry whose process is gone is dropped"
is about the process, not the console. The record of a console stays until
the operator ends the console.

**D7, changed.**

- The session id that Ralphy keeps is the *current* one. An operator can
  change the conversation inside the agent (`/clear`, `/resume`), and the
  turn source then reports a new lead session. The daemon writes the lead
  session's id to the custody record each time it changes.
- With no turn source (Copilot, Cursor), Ralphy knows only the id it chose
  at launch. If the operator changed the conversation inside the agent, a
  reactivation opens the one of the launch. The hint of Deactivate says so.
- On a reactivation the daemon gives the agent state the id from the custody
  record. An agent may not report it again: `agy` sends no `SessionStart`
  for a resumed conversation.
- The capability belongs to the console, not to the agent. A Codex console
  in a project with its own hooks has no turn source.
- `agy` reports no wait for a permission. Its state stays `working` and then
  becomes `unknown`; both block, so the trigger does not end it while it
  waits.
- "Kimi: no" means that Ralphy does not learn Kimi's session id. Kimi can
  resume a session by id.
- Before OpenCode is turned on: whether its consoles share one server
  process, in the version installed. If they do, a console's tree is not the
  conversation's only process.

**D8, changed.** After a reactivation, the veil goes away when the agent has
drawn visible text, not at the first bytes from the PTY. If the agent ends
before that, D19 applies. The key that reactivated a Hibernated console is
not sent to the new agent.

**D10, changed: the memory trigger is a controller with limits.**

- It watches the resource that is short and orders the consoles by what
  each gives back of that resource: private commit when commit is short,
  memory in use when memory is short.
- On Linux the signal is the available memory and the free swap. PSI
  `memory.pressure` is a second signal only: it measures the time tasks
  wait, and it reads zero while idle consoles fill the memory.
- It deactivates one console, waits, and measures again. It starts above
  one limit and stops below a lower one. A console that the operator
  reactivated is not deactivated again for a time. The limits, the wait and
  that time come from the survey (D17).
- When no console can be deactivated, it does nothing and says so in the log
  and in the ADE.
- A WSL peer cannot see the memory of the Windows host. When the Windows
  daemon is over its limit, it asks its local WSL peer to run one round. The
  peer still decides and acts on its own consoles (D1). How much of that
  memory goes back to Windows is measured.
- macOS has no trigger yet. Deactivate is by hand there.
- The trigger first ships as a record only: it logs what it would
  deactivate, and the operator compares that with what happened.
- `T_BE` is no longer part of the decision. It was an analogy: its bound
  holds only when the costs have one unit, and here they do not. The
  idle-time trigger stays off by default, and its limit is a plain setting.

**D18, changed: a restart asked from inside a console is done from outside
it.** `ralphy daemon restart` stops the old daemon before it starts the new
one (`crates/ralphy-cli/src/daemon/restart.rs`). Inside a console, the
command ends with the old daemon, before it starts anything, so breakaway
alone does not help. The command first starts a coordinator outside the
console's container: with breakaway on Windows, in its own session in
`process-group` mode. The coordinator stops the old daemon and starts the
new one. Where systemd or launchd owns the daemon, it does the restart. The
command inside the console ends with its console, and the operator reads
the result from the daemon. A process that breaks away still leaves its
console.

**D19. Hibernation is an operation with steps, and it can fail.**

1. The daemon marks the console Deactivating in the custody record and
   takes no more input for it.
2. It reads the members again and checks the blockers again. A change stops
   the operation.
3. It saves the screen and the current session id.
4. It ends the container.
5. It waits until the container is empty. If the wait ends first, the
   console shows an error and is not Hibernated.
6. It marks the console Hibernated.

A daemon that starts and finds a console Deactivating finishes the
operation: Hibernated when the screen and the id were saved, a placeholder
when not. When a resume fails (the agent ends before it draws), the console
stays Hibernated and shows the error. The daemon never opens a new
conversation in its place.

**D20. Whether the agent is asked to exit before step 4 is measured, per
agent.** Ending the container is a kill. The measure is whether the
conversation resumes, with its last turn, after a kill. An agent that loses
data gets its own exit step, with a time limit, before the kill.

**Considered options, added.**

- **Let the trigger act on an old `unknown` state when CPU and I/O are
  zero.** It would free the consoles that the operator interrupted. It would
  also end an agent that waits for the network with no CPU. The survey
  counts the consoles first.
- **Make `agy` manual only.** The rule for `unknown` already keeps the
  trigger away while `agy` waits.
- **A grace period for every agent.** The agents' stores are made to
  survive a crash. D20 measures before it adds a wait to every Deactivate.

**Compliance, added.**

- D3, D7, 2026-11-16: not checked by code: behavior, pinned by the tests of
  the blocker set and of the session id in the custody record.
- D10, 2026-11-16: not checked by code: behavior, pinned by the tests of the
  controller's rounds.
- D18, 2026-11-16: not checked by code: needs a live daemon.
- D19: not checked by code: behavior, pinned by the tests of each step's
  failure and of the start-up pass.
- D20: not checked by code: needs a live agent CLI.

**Open before the build, added.**

- for slice 1: the conversation after a kill, per agent (D20); a restart
  from inside a console in each container mode (D18); a change of
  conversation inside each agent, and the id the turn source reports (D7);
  whether OpenCode consoles share a server; a reactivation while a hidden
  browser tab holds the writer slot (D9);
- for slice 2: the CPU and I/O limits of D3; the consoles in
  `agent_state_unknown`, per agent; the memory the Windows host gets back
  when the WSL peer deactivates a console.

## Amendment 2026-12-17 — the custody record keeps the root in every mode

Changes D6 and one sentence of the amendment of 2026-11-15. The rules not
named here stay.

**D6, changed.** The custody record keeps, for each console, its root
process: PID, creation time and executable. It keeps them in every container
mode, not only in `process-group` mode. In `job` and `cgroup` modes the
start-up pass finds that root gone, because the death of the daemon ended the
container, and drops it. A process is ended only when all three values match.

The reason is order of work. The start-up pass can ship before the container
modes, and it needs the root identity from the first day.

**Facts corrected.**

- The Cursor agent does not use `create-chat`. Ralphy makes a v4 UUID and
  passes it with `--resume`. The CLI accepts an id that never existed. This is
  measured in headless mode only.
- The Context cites symbols, not line numbers: `ManagedSession::write`,
  `ManagedSession::resize` and the `Event::PtyWrite` arm of `session/screen.rs`.

**Compliance, added.**

- D6, 2026-12-17: not checked by code: behavior, pinned by the tests of the
  start-up pass.

## Amendment 2026-12-20 — two states, and one way to come back

Changes D1, D2, D3, D6, D7, D8, D10, D13 and D19, withdraws D5, D14 and
slice 3, and adds D21 to D25. The rules not named here stay. Where an earlier
text says Hibernated or Inactive, read **inactive**; where it says
Reactivate, read **Continue**.

**Why.** The earlier text had one name for each reason a console does not run
(Suspended, Hibernated, a placeholder, ended) and one name for each way back
(Reactivate, Relaunch, Restart, Wake). The operator has one question: can
this conversation continue? The states now answer that question only.

**What was measured on 2026-12-20** (Claude Code 2.1.353, interactive, Haiku,
Windows 11, in a ConPTY; the whole process tree ended with
`taskkill /T /F`; the id read from the hooks; short conversations):

| Case | Result |
| --- | --- |
| Tree ended right after a turn ended (3 runs) | `--resume <id>` continued; the last reply was there |
| Tree ended while the agent wrote | continued; the last request was there |
| Tree ended during a Bash command | continued; the agent said the result was not known |
| `/clear` | `SessionStart` with source `clear` gave a new id at once; the new and the old id both resume |
| Tree ended after `/clear`, before a message | the new id resumed, as an empty conversation |
| `/resume <old id>` in the agent | `SessionStart` with source `resume` gave the old id |
| `--resume` from another folder | continued |
| `--resume` of a launch that never got a message | the CLI ended: "No conversation found" |
| `--resume` while the first process still ran | both ran; the CLI did not refuse |
| `--session-id` with an id that has a conversation | the CLI ended: "already in use" |

All 10 resumes of a conversation that had messages answered a question about
its earlier text. A resumed agent showed its prompt in 0.6 to 1.3 seconds in
a trusted folder. Not measured: a long conversation, an end during the
first turn, an open permission prompt, Linux, macOS, and the daemon's own
end of the container.

**D2, replaced. A console is active or inactive.** *Active*: its process
runs. *Inactive*: no process runs and the console stays on the desk, until
the operator closes it. Every way to stop gives the same inactive state: a
Deactivate, an agent that exits, a daemon restart, a crash, a reboot.
Starting and Stopping are steps that the ADE shows, not states that the
record keeps. There is no Suspended: D5, D14 and slice 3 are withdrawn.

**D1, D8, changed. There are three actions, and Close.**

| Action | Offered on | What it does |
| --- | --- | --- |
| **Deactivate** | an active agent console | ends the processes and keeps the conversation |
| **Continue** | an inactive console that can continue (D21) | starts the agent on the same conversation |
| **Start new** | every console | starts a new conversation in the same console |

- Start new replaces Restart and Relaunch. It asks first when an agent runs
  or a conversation can continue.
- Wake is not a separate choice. Continue and Start new first wake the
  console's host when it is asleep and can be woken.
- Deactivate is hidden on an Always on console, on a free console, and in a
  window that only watches the console. The daemon also refuses to
  deactivate an Always on console. It is disabled, with the reason, on an
  agent that cannot continue (D7), and while the console starts or stops.
- Deactivate asks first when the agent is in a turn, waits for an answer,
  left a work process, or has a state that is not known. The question names
  what is lost. Its hint always says that text not sent is lost.
- The CLI verbs are `ralphy console deactivate`, `continue` and `new`. They
  run only from the operator's own terminal: inside a console they refuse,
  so an agent never stops or starts a console. They act on the consoles of
  this computer's daemon. Deactivate and `new` ask first, as the page does;
  `--yes` answers. The daemon starts the console with no page open
  (`POST /api/sessions/start`), and an open page then joins it.

**D21. The daemon says which action is the main one.** The first rule that
holds decides:

1. The host cannot be used and cannot be woken: no action, and the reason.
2. The record has a conversation that can continue, and the folder of the
   console exists: Continue.
3. Otherwise: Start new. When the worktree is gone, the button says that it
   starts in the primary tree. Claude can resume from another folder, but the
   conversation may name files that are gone.

A click on the veil does the main action. When an action needs a
confirmation, the click asks it. An agent console that ends by itself
becomes inactive at once: the daemon saves its last screen, and its window
shows that screen and the main action.

**D22. The conversation id is saved when it becomes known, not when the
console stops.** So a crash loses the last screen and not the conversation.

- The daemon chooses a new id for each Start new, and never uses one twice.
- An id from a launch counts only after the first prompt was sent. Before
  it, there is no conversation to open.
- An id that the turn source reports after a change inside the agent
  (`/clear`, `/resume`) replaces the old one at once. Waiting for a prompt
  would reopen the conversation that the operator cleared.
- The status line therefore carries the source of a `SessionStart`. It does
  not today.

**D6, changed. The custody record has one entry per desk record**, not one
per launch. A new launch updates the entry. The entry holds the conversation
id and whether it can continue. A daemon start ends the orphans and makes
the entry inactive; it does not remove it, and neither does a reboot. Close
removes it, with its screen. Today a launch adds an entry, and a start
removes the ended ones (`session/manager/custody.rs`). With no saved screen,
the console shows one sentence in its place: "The last screen was not saved."

**D23. One operation at a time per console.** Deactivate, Continue, Start new
and Close hold the claim of the desk record (`RecordClaim`) until they end. A
second Continue joins the session that the first one started. The CLI does not
refuse a conversation that is already open, so the daemon must.

**D24. A Continue that fails changes nothing.** When the agent ends before it
draws, the console stays inactive, shows the error, and offers Continue and
Start new. The daemon never starts a new conversation in place of the one
that failed.

**D7, changed.** An agent can continue only after the measurements above were
made with its interactive CLI. Today that is Claude Code on Windows. Every
other agent has Deactivate disabled until then. This replaces the column
"Hibernated" of the table of 2026-11-15. In that table, Copilot now has a
turn source: its hooks (`state_source` in `agent_state.rs`).

**D3, D10, changed.** The memory trigger and the idle-time trigger stay as
decided: they Deactivate, they are off by default, and they come after the
manual action. The blockers are those of 2026-11-16, with `no_resume` read as
"cannot continue". The blockers of slice 3 are not built.

**D9, changed.** The rule holds for every console, not only a relaunched
agent: an Always on console and `ralphy console continue` also start with no
page. A query that a page leaves without an answer, because it detached first,
is answered by the daemon when the writer slot is free.

**D13, changed.** A daemon start starts only the Always on consoles, and each
one continues its conversation when it can. When that Continue fails, D24
holds. With no conversation to continue, it starts a new one.

**D19, changed.** The steps stay, without the Deactivating mark: the record
already has the id, so a daemon that died between two steps finds an inactive
console like any other. If the container is not empty when the wait ends, the
console stays active and shows the error.

**D20, answered for Claude Code.** No exit step is needed before the kill.

**D25. The order of the work.**

1. Claude on this computer: the id in the launch and in the record, one entry
   per desk record, and the status line's source.
2. Deactivate, Continue and Start new in the daemon and in the ADE.
3. Each other agent, after its own measurements.
4. Consoles of peers and the CLI verbs. `PEER_PROTOCOL_VERSION` does not
   rise: the routes are new and the fields are optional. An older peer sends
   no `deactivation`, so its consoles offer no Deactivate, and its main
   action is not known, so the button keeps its plain label.
5. The memory trigger.

**Considered options, added.**

- **Keep Suspended for the agents that cannot continue.** It needs an
  undocumented call on Windows, does not give commit back, and adds a second
  kind of stop that the operator must understand.
- **Keep Relaunch and Restart as two actions.** Both start a new session in
  the same console. One name is enough.
- **Ask the agent to exit before the kill.** The measurements show no loss
  for Claude. The question stays open for each other agent.

**Compliance, added.**

- D1, D2, D21, 2026-12-20: not checked by code: behavior, pinned by the tests
  of the rule that picks the main action. That the page works out no state of
  its own is reviewed in the PR.
- D6, D22, 2026-12-20: not checked by code: behavior, pinned by the tests of
  the custody record and of its start-up pass.
- D7, 2026-12-20: not checked by code: needs a live agent CLI.
- D9, 2026-12-20: not checked by code: behavior, pinned on Windows by the
  tests of a start with no page and of a writer that leaves without an answer.
- D13, D23, D24, 2026-12-20: not checked by code: behavior, pinned by the
  tests of two actions at once, of a Continue that fails, and of the start
  pass.
- D25: not checked by code: manual, the order of the work.

## Amendment 2026-12-22 — the measurements of the other agents

Changes D7 and D20, and adds to D22. The rules not named here stay.

**How it was measured.** Each interactive CLI ran in a PTY (ConPTY on
Windows 11, a `pty` in Ubuntu 22.04 under WSL), in a new folder, with a cheap
model. The whole process tree was ended as the daemon ends it: `taskkill /T
/F` on Windows, the process group on Linux. The conversation id was read
from the agent's own hook or plugin lines, the same fields that `ralphy hook
status` copies. A resumed agent was asked about a number from its first
message.

**Antigravity CLI 1.5.32, Windows, Gemini Helium (Low).** The resume flag is
`--conversation <id>`. agy takes no id at launch; its `SessionStart` comes
with the first prompt of a new conversation, and each prompt line
(`PreInvocation`) carries the id of the conversation.

| Case | Result |
| --- | --- |
| Tree ended right after a turn (3 runs) | continued; the last reply was there |
| Tree ended while the agent wrote | continued; the part already written was kept |
| Tree ended during a shell command | continued; the agent said the command did not finish |
| `/clear` | no line at once; the next prompt gives the new id |
| Tree ended after `/clear`, before a message | the old id continued |
| `/resume` inside the agent | no line at once; the next prompt gives the other id |
| Resume from another folder | continued |
| A launch that never got a message | no id, so nothing to continue |
| Resume while the first process still runs | both ran; agy warns and does not refuse |

**OpenCode 2.3.2, Windows, `--standalone`, free OpenCode models.** The
resume flag is `--session <id>`. Ralphy's plugin writes `session.created`
when it first sees the lead session, at the first prompt, and each busy
line (`session.status`) carries the session id. `--session` also creates a
session, but only with an id of OpenCode's own form (`ses_` and 26
characters): a UUID is refused. Ralphy does not choose the id; it keeps the
one the plugin reports.

| Case | Result |
| --- | --- |
| Tree ended right after a turn (3 runs) | continued; the last reply was there |
| Tree ended while the agent wrote | continued; the request was kept, the part written was not |
| Tree ended during a shell command | continued; the agent said the command was interrupted |
| `/new` | no line at once; the next prompt gives the new id |
| Tree ended after `/new`, before a message | the old id continued |
| Another session chosen inside the agent | no line at once; the next prompt gives the other id |
| Resume from another folder | continued, in the folder of the session |
| A launch that never got a message | no id, so nothing to continue |
| Resume while the first process still runs | both ran; no refusal |

**Claude Code 2.1.350, Linux (WSL), Haiku.** Every case of 2026-12-20 gave
the result it gave on Windows: `--resume <id>` continued 3 runs of 3, a
never-used id ended with "No conversation found", a used `--session-id`
ended with "already in use", and `/clear` and `/resume` gave the new id at
once. A resumed agent showed its prompt in under one second.

**Antigravity CLI 1.5.25 and OpenCode 2.3.2, Linux (WSL).** Every case
above gave the result it gave on Windows, with the process group ended. No
process of the agent was left: the `sleep 60` that agy ran died with the
group. agy on Linux asks before it runs a shell command; the case approved
it. A resumed agy showed its prompt in under one second, OpenCode in under
two seconds after the first run (4 s on the first).

**Codex CLI 0.179.0, Windows, GPT-6.3-Astra (low).** The resume subcommand
is `codex resume <id>`, before the other arguments. Codex takes no id at
launch; its `SessionStart` (source `startup`) comes with the first prompt,
and a resumed launch sends `SessionStart` with source `resume`. Its hooks
have Claude Code's names, so the record follows them the same way.

| Case | Result |
| --- | --- |
| Tree ended right after a turn (3 runs) | continued; the last reply was there |
| Tree ended while the agent wrote | continued; the request was kept, the part written was not |
| Tree ended during a shell command | continued; the agent said the command was stopped |
| `/new` | no line at once; the next prompt gives the new id |
| Tree ended after `/new`, before a message | the old id continued |
| `/resume` of another conversation inside the agent | no hook at all after it, also on later prompts |
| Resume from another folder | Codex asks which folder to use |
| A launch that never got a message | no id, so nothing to continue |
| Resume while the first process still runs | refused: "open in another app" |

The `/resume` case is a limit the operator accepted on 2026-12-22. After it,
the record keeps the conversation from before the `/resume`, so Continue
opens that one, and the agent state of the console stays silent until the
console ends. No conversation is lost: Codex keeps each one, and `/resume`
opens the other again. Continue launches in the folder of the record, so the
folder question does not come up.

**Codex CLI 0.179.0, Linux (WSL).** Every case above gave the result it gave
on Windows, with the process group ended, and no process was left. The
`/resume` case was not run again: it is the same version.

**Claude Code 2.1.352, macOS 12.7.6 (Intel), Haiku.** Every case of Claude
Code gave the result it gave on Windows and Linux, with the process group
ended, and no process was left. The operator decided on 2026-12-22 that this
one agent stands for the others on macOS: the platform part of Continue is
the end of the process group, which is the same for every agent, and agy,
OpenCode and Codex resume in the same way on Linux.

**Not measured.** Copilot CLI 1.0.129 (the monthly quota of the account was
used up), Cursor agent 2026.12.15 (the free limit of the account was used
up) and Kimi Code 0.29.0 (its sign-in had expired) could not run one turn.
They stay disabled until their measurements. Kimi reports its id in
`SessionStart` at launch, before a prompt.

**D7, changed.** These consoles can continue, on Windows, Linux and macOS:
Claude Code, Antigravity, OpenCode, and Codex with the `/resume` limit. On
macOS only Claude Code was measured.

**D22, added.** agy and OpenCode report a change inside the agent at the
next prompt, not at once. A console ended after `/clear` or `/new` and
before a message continues the conversation from before the change. Nothing
is lost: the new conversation was empty.

**D20, answered for agy, OpenCode and Codex, and for Linux and macOS.** No exit step is
needed before the kill.

**Compliance, added.**

- D7, 2026-12-22: `Agent::can_continue` names the agents.
  The measurements are not checked by code: they need a live agent CLI.
- D22, 2026-12-22: pinned by the tests of the conversation that a turn source
  reports.

## Amendment 2026-12-22 (2) — Deactivate for an agent that cannot continue

Changes D7 and the rules of Deactivate of 2026-12-20. The rules not named
here stay. Asked by the operator in #1490.

**Context.** An agent that cannot continue its conversation (Copilot, Cursor
and Kimi today) had Deactivate disabled. The operator who did not need such
an agent for a while could only Close its console, which takes it off the
desk, or leave it running and holding memory. After a daemon restart the
same console is inactive anyway, and its main action is Start new.

**D7, changed.** Deactivate is offered on every agent console of a desk
record, also when its agent cannot continue. For such an agent it asks
first, and the question says that the conversation ends (the reason
`conversation_ends`). After it, the console is inactive with its saved
screen, as after a daemon restart, and its main action is Start new. When
the agent later passes its measurements, it continues with no other change.
`Blocked::CannotContinue` stays only so that the reply of a peer on an older
build still reads.

**D3, D10, unchanged.** The memory trigger and the idle-time trigger never
deactivate a console whose agent cannot continue: "cannot continue" stays a
blocker. Only the operator ends a conversation that cannot come back.

**The words the operator reads.** The ADE says **Sleep** for Deactivate and
**Wake** for Continue, with a moon on a sleeping console
(`docs/design-system/console-sleep-row.md`, `console-veil.md`). It is a
choice of the screen, not of the domain: the glossary, the code, the CLI and
this ADR keep Deactivate and Continue. "Wake" also names the act that wakes
a sleeping peer; both bring back with one click something that does not run.

**Considered options, added.**

- **Keep Deactivate disabled.** It leaves the operator a choice between
  Close and a process that holds memory for nothing.
- **Suspend the process of such an agent.** Rejected on 2026-12-20, for the
  same reasons.

**Compliance, added.**

- D7, second amendment of 2026-12-22: pinned by the daemon test of the offer
  of an agent that cannot continue, the CLI test of the question, and the UI
  tests of the Sleep item and the moon of the veil.

## Amendment 2026-12-23 — Always on is for agents, and the gear is gone

Changes D8, D10, D11 and D13, and the rules of Deactivate of 2026-12-20. The
rules not named here stay. Asked by the operator after using the ADE.

**D10, D11, D13, changed. Only an agent console can be Always on.** A free
console has no conversation to keep, and its shell can be opened again with
one click. The daemon starts no free console by itself, also when an older
build marked its record, and so none of a WSL peer.

**D10, changed. The title bar has no gear.** Start new is a button in the
title bar again. Always on is a switch beside Sleep, in the row menu of the
Consoles view; a right click on the title bar opens the same menu, because the
view lists only the open project. While Always on is on, Deactivate is shown
disabled with its reason, and no longer hidden.

**D8, changed. An inactive console always shows its hint,** not only on
hover: a touch screen has no hover, and the operator did not find how to
continue. The row menu offers Continue too.

**Deactivate, changed.** It also asks first when the conversation got no
prompt yet, because there is nothing to continue after it. The reason is the
same `conversation_ends`, so no reply changes.

**Considered options, added.**

- **Keep Always on for free consoles.** It served a shell or a server that
  must come back after a restart. The operator does not use it.

**Compliance, added.**

- D10, D13, 2026-12-23: pinned by the daemon test of the records a start picks
  and by the UI tests of the sleep row.

## Amendment 2026-12-23 (2) — the idle-time trigger

Changes D3 and D10, the order of D25, and the reasons that Deactivate asks
for. The rules not named here stay. Decided with the operator, question by
question.

**D10, D25, changed. The idle-time trigger is built first.** It needs no
measurement of memory. The memory trigger stays for later. The idle-time
trigger does not start as a record only: it is off by default, a Deactivate
keeps the conversation, and one click continues it. Each Deactivate by the
trigger writes one log line with its idle time.

**The setting.** Each daemon has its own: on or off, and one idle time for
all its consoles. It is off by default. The page proposes 60 minutes, and the
limits are 10 minutes and 7 days. There is no time per console: Always on is
the exception.

**D3, changed. What idle means.** The clock of a console starts at the end of
its last turn, or at the operator's last input, whichever is later. The CPU
and the I/O of its processes do not count: an agent that finished uses a
little CPU, and it would never be idle. To look at a console is not a use.
The clock starts again when the setting changes and when a console continues.
It also starts again when the operator opens or dismisses a request of the
console, and when they turn Always on off: these are acts on the console, and
without this rule it could go to sleep some seconds later. Another blocker that
ends does not start the clock again.
The time that the computer sleeps does not count. A turn ends the same way for
the clock when it finished, failed or met a limit. A reply that the terminal
sends by itself, and a move of the pointer with no button, are not input. Just
before the end, the trigger reads the use of the console again, and a console
in use keeps running.

**D3, changed. The idle blockers** are now:

| Blocker | Holds while |
| --- | --- |
| `always_on` | the console is Always on |
| `working` | the agent is in a turn, or its background tasks run |
| `waiting` | the agent waits for an answer |
| `unknown_state` | the daemon cannot say what the agent does |
| `work_processes` | a work process runs, or the processes were not read yet |
| `conversation_ends` | the conversation cannot continue |
| `scheduled_tasks` | the agent has a scheduled task |
| `open_request` | an attention request of the console is open |
| `unsent_text` | text was typed or pasted, and Enter did not follow |

- *Scheduled tasks.* A Claude Code `Stop` names them in `session_crons`: the
  cron tasks, the wakeups and `/loop`. They fire only while the process runs,
  and a loop that sets its own pace does not come back with `--resume`. The
  cron tasks do, so the custody record keeps that the conversation has one. Another
  agent does not report them, so the page tells the operator to use Always on.
- *Work processes.* A console that starts in no container has no reading of
  its processes, so they do not hold it.
- *Open request.* The request "tell me when it is done" lives with the
  session, so a Deactivate would remove it before the operator saw it.
- *Unsent text.* The daemon does not read the terminal, so it does not know
  what is in the prompt. Ctrl+C clears the prompt; text removed with Backspace
  still holds the console until an Enter. A key pressed while the agent waits
  for an answer is the answer, not unsent text. An arrow, a click or a scroll starts the clock again
  and does not hold the console.

**Deactivate, changed.** It also asks first when the agent has a scheduled
task.

**A failure.** When a Deactivate by the trigger fails, the console stays as it
is, and the trigger tries again after one more whole idle time.

**What the operator sees.** The row menu says when the console will be
deactivated, or the first blocker that holds it. An inactive console says that
its idle time ended it. There is no notice before.

**Later, in a second change.** A button that deactivates every idle console
now, after it shows the list, and a CLI verb for the setting. Built: see the
amendment 2026-12-23 (3).

**Considered options, added.**

- **Count the activity of the processes as use.** See D3 above.
- **Any key holds the console until the next turn.** The daemon receives a
  click and a scroll as input too, so a console would stay active for a scroll.
- **A notice some minutes before.** Nothing is lost, so it would only
  interrupt.

**Compliance, added.**

- D3, D10, 2026-12-23 (2): not checked by code: behavior, pinned by the tests
  of the blockers, of the clock and of a pass of the trigger.

## Amendment 2026-12-23 (3) — the operator deactivates the idle consoles together

Adds the two parts that amendment 2026-12-23 (2) left for later. Its rules stay.

**Every idle console, now.** Settings has a button that deactivates each
console that no idle blocker holds. It does not wait for the idle time, and it
works also while the trigger is off. The blockers are those of the trigger.

- *The list comes first.* The page shows the name of each idle console and how
  long ago it was used, and how many other consoles stay active. This time is
  the time on the clock, so the time that the computer slept counts in it.
- *Only the consoles of the list.* The page sends back the ids that it showed.
  The daemon reads the blockers again, and a console in use keeps running. So
  does a console that was used after the daemon made the list: the page sends
  the time of the list too.
- *A turn that just ended holds its console for 10 seconds.* The notice that
  the operator asked for (ADR-0085 D11) opens a few seconds after the turn, and
  a Deactivate before it would remove it.
- *The processes are read for the request.* Nothing keeps them read while the
  trigger is off.
- *This daemon only.* A peer is asked on its own page, as for the setting.
- *The veil says nothing of an idle time:* the operator ended the console.

**The setting in the CLI.** `ralphy console auto-sleep on [--after <minutes>]`,
`off` and `status`. An agent in a console can read the setting, and cannot
change it. The CLI has no verb for the button.

**Compliance, added.**

- 2026-12-23 (3): not checked by code: behavior, pinned by the tests of the two
  routes, of the button and of the CLI verb.

## Amendment 2026-12-23 (4) — one Start for every inactive console

Changes the words of the amendment 2026-12-22 (2) and the row menu of
2026-12-23. The rules of the daemon and the CLI stay. Asked by the operator.

**Context.** A stopped console that cannot continue showed a disabled Sleep
and "Start new…". The operator did not find how to turn it on, and read
"Start new" as "open another console". A click on the veil did the same thing
as "Start new…", but only the menu asked first.

**The words the operator reads, changed.** The main action (D21) is **Start**,
for Continue and for Start new, in the menu, on the button and in the hint of
the veil. It asks nothing in either place. The hint says "Sleeping" when the
conversation comes back and "Stopped" when it does not. "Wake" is only for a
sleeping peer.

**Start new, changed.** The ADE shows it as "New conversation", or "New
session" on a free console. It still asks first. When the main action is
already Start new, there is no conversation to leave, and the ADE does not
show it a second time.

**A free console, changed.** Its row menu has Start while it does not run.

**Considered options, added.**

- **Keep "Wake" for every stopped console.** It would promise a conversation
  that does not come back.
- **Ask before a Start that begins a new conversation.** The conversation is
  already lost at that point, and the veil never asked.

**Compliance, added.**

- D21, 2026-12-23 (4): not checked by code: behavior, pinned by the UI tests
  of the veil, of the sleep row and of the row menu.

## Amendment 2026-12-24 — fewer words about the automatic sleep

Changes "What the operator sees" of the amendment 2026-12-23 (2). Asked by the
operator: long text on these screens does not help a reader whose first
language is not English.

- *The row menu has no line about the automatic sleep.* It no longer says when
  the console will be deactivated, or what holds it. The daemon still works
  both out, and `/api/sessions` still has them.
- *Settings has one short line for the switch, and none for the idle time.* It
  no longer lists the blockers. That the daemon sees the scheduled tasks of
  Claude Code only is now the tooltip of that line.

## Amendment 2026-12-28 — the active consoles come back

Changes D6, D10 and D13. The rules not named here stay. Decided with the
operator, question by question, and reviewed by an independent agent.

**Context.** After a restart, an update or a crash, only an Always on console
starts by itself. The operator starts every other console with a click, one by
one, also the ones that ran a moment before.

**What was measured on 2026-12-28** (Windows 11, a daemon with its own store,
a free console; what the custody record says after the daemon is gone):

| How it stopped | Console marked ended | Screen saved |
| --- | --- | --- |
| A clean stop | no | yes |
| The daemon was killed | no | no |
| The console ended first, then a clean stop | yes | yes |

So the record already says which consoles were active. The third row is the
risk: when the system ends the agent before the daemon, the console looks like
one that ended by itself. Not measured: a real shutdown, systemd, launchd, and
many consoles that start together.

**D13, changed. The automatic start.** When the daemon starts, it starts by
itself:

1. each Always on console, as before;
2. each agent console that was active when the daemon stopped and whose
   conversation can continue. It only continues: when it cannot, the console
   stays inactive with its last screen, and no new conversation starts.

An inactive console stays inactive: one that the operator or the automatic
sleep deactivated, and one whose agent ended. It makes no difference why the daemon
stopped: a restart, an update, a crash, a reboot or `ralphy daemon stop`.

- *Order.* The Always on consoles first, then the order of the desk. They go
  through the start queue (D12), and a click goes before them.
- *Facts are read again before each start.* A console that the operator closed
  or started, or a daemon that is stopping, ends the start of that console.
- *No message.* The daemon sends no prompt, also when it stopped in the middle
  of a turn, and shows no notice of it. The conversation shows where it was.
- *This daemon's desk only.* A console that a page opened on a peer has its
  desk record on the other daemon, so the peer does not start it by itself.

**D10, changed. One switch per daemon.** The automatic start of the consoles
that were active is on by default. It gives back what the operator had open, so
it ends nothing. It is a key of its own beside the automatic sleep. When it is
off, only the Always on consoles start.

**D6, changed. Two new facts in the custody record.**

- *Still to start*, on an entry: the start-up pass sets it on each entry that
  was not ended, before it marks the entry ended. A start replaces the entry
  and so removes the mark; a start that failed, a Close, and a start of the
  daemon with the switch off remove it too. A daemon that stops in the middle leaves the
  mark, and the next one goes on.
- *Starts that did not settle*, one number for the daemon: it grows by one at
  each start. It goes back to zero 5 minutes after the last automatic start
  ended, when a stop is asked for, and on Linux after a reboot. A record of an
  older build has no number, and counts as zero.

**D13, added. The guard against a crash loop.** When the last two starts of the
daemon did not settle, the daemon starts no console by itself, Always on
included, and says why in `daemon.log`. The marks stay, so the next start
after one that settled starts these consoles. One start is not enough to act on: a
computer that restarts just after the login looks the same. The 5 minutes are
an internal value, tuned by use.

**D6, added. A stop ends no console in the record.** From the moment that a
stop is asked for, the end of a console no longer marks its entry. Deactivate
still does.

- *systemd.* The unit gets `KillMode=mixed`, so the first signal goes to the
  daemon only. The default sends it to every process of the unit, the agents
  included. A unit that is already installed must change too.
- *A shutdown of Windows.* The daemon hears Ctrl+C and its own stop request,
  not a shutdown. How Windows orders the end of the daemon and of the agents is
  measured first. When the agents end first, the daemon listens with a hidden
  window (`WM_QUERYENDSESSION`, `WM_ENDSESSION`). When the daemon ends first,
  only the last screens are lost, and the operator decides whether that is
  worth a window. When a shutdown is cancelled, the daemon marks ended each
  entry that has no live session.

**Considered options, added.**

- **Only Always on, as before.** The operator must mark each console before
  the restart.
- **Only the consoles used lately.** The result depends on the hour, and the
  record does not keep the last use.
- **A new conversation for an agent that cannot continue.** It looks as if the
  agent came back, and its context is gone.
- **Send "continue" to an agent that was in a turn.** It can repeat work that
  was already done, such as a push or a migration.
- **The tray hears the shutdown.** Not everybody runs it, and two processes
  would have to agree within some seconds.
- **Freeze the processes.** A frozen process does not survive a reboot.

**Compliance, added.**

- D13, 2026-12-28: not checked by code: behavior, pinned by the tests of the
  consoles that a start picks, of a start that only continues, and of the guard.
- D6, D10, 2026-12-28: not checked by code: behavior, pinned by the tests of
  the start-up pass, of a stop, and of the setting; the systemd unit by the
  test of its text.

## Amendment 2026-12-28 (2) — a console on the desk of another daemon

Changes D6. The rules not named here stay. Issue #1588.

**Context.** A console that a page opens on a peer has its desk record on the
daemon of the page, and its entry in the custody record of the peer. A start of
the peer kept only the ended entries of its own desk, so it removed that entry,
and Start opened a new conversation.

**What was measured on 2026-12-28** (Windows 11, two daemons with their own
stores, a stand-in for Claude Code; before the change):

| Case | Entry after the start of the peer | Start |
| --- | --- | --- |
| A clean stop of the peer | removed | a new conversation |
| The peer was killed | removed | a new conversation |
| The record also on the desk of the peer | kept | the same conversation |
| The console closed in the page while the peer was off | removed | none |

The last row was right only because the start removed every such entry.

**D6, changed. An entry names the daemon whose desk has its record.** The
daemon that relays a launch for a desk record sends its id with it. An entry
without that id belongs to the desk of the daemon that hosts the console.

- *A start* keeps the ended entries of its own desk, as before, and those of
  other desks, without the mark *still to start*: only the daemon that has the
  desk starts its consoles.
- *The daemon that has the desk tells each peer its records* every minute, and
  when a record leaves the desk. The peer removes each ended entry of that
  daemon that is not in the list, with its saved screen. So a console that was
  closed while the peer was off is removed when both run again. A desk that
  cannot be read is not told.
- *A limit.* A start keeps the 120 newest ended entries of other desks, which is
  four full desks: a daemon that never comes back cannot close its consoles.

The peer protocol version does not rise: an older peer ignores the id and
answers 404 to the list. An entry written before this change has no id, so the
first start of the new version still removes it.

**Considered options, added.**

- **Remove nothing at a start.** A console closed while the peer was off would
  stay for ever.
- **The peer asks the other daemon for its desk.** A peer does not always know
  the daemon that dials it, and cannot always reach it (ADR-0067).
- **Keep the closes that did not arrive and send them later.** The list needs no
  queue on disk, and a list that is lost is repaired by the next one.

**Compliance, added.**

- D6, the desk of another daemon: not checked by code: behavior, pinned by the
  tests of the start-up pass, of the list, and of two daemons.

## Amendment 2026-12-28 (3) — what a real shutdown does

Answers the question that D6 left open, and changes one of its rules.
Issue #1587.

**What was measured on 2026-12-28.** Each case used a daemon with its own store
and three stand-ins for Claude Code, once per row. The Windows build was main
`81b844e1e`; the Linux and macOS builds were `b01362ca4`.

*Windows 11, build 26300.* "Gap" is the time from the end of the first
`console-launcher` to the end of the daemon.

| Case | Ends first | Gap | Marked ended | Screens saved |
| --- | --- | --- | --- | --- |
| Restart | the agents | 48 ms | 0 of 3 | 0 |
| Sign out | the agents | 344 ms | 2 of 3 | 2 |
| Restart, cancelled by the operator | the agents | 19 ms | 0 of 3 | 0 |
| Restart, cancelled, second run | the agents | 13 ms | 0 of 3 | 0 |
| Restart that Windows forced after a program refused | the agents | 17 ms | 0 of 3 | 0 |

- The daemon got no request to stop in any case. A console is marked ended when
  the daemon lives long enough to see its agent end. A console marked ended does
  not come back by itself, so the result depends on some milliseconds.
- The operator's own daemon and tray kept running in both cancelled restarts. In
  the first one its two real Claude Code agents ended, and were marked ended; in
  the second one its agent kept running. Why they ended differently from the
  processes of the measurement is not known.
- A hidden window gets `WM_QUERYENDSESSION` and `WM_ENDSESSION`. At the level
  0x3FF of `SetProcessShutdownParameters` it got them 39 ms to 92 ms before the
  first agent ended (19 ms in the forced restart). In the sign out it did not return from `WM_ENDSESSION`:
  Windows waited 5.0 s, and the daemon and the agents ran during that time.
- Windows sends both messages to one level before it asks the next one. In the
  cancelled restart, the window at 0x3FF was told that the session ends before a
  window at the normal level (0x280) refused. It was not told of the cancel, and
  Windows ended its process.
- The windows of one level do not wait for each other. In the second cancelled
  restart, six more windows at 0x280 were told that the session ends while the
  one that refused still blocked it, and Windows ended all six processes.
- A process at a low level (0x100) was alive after both cancels. In the second
  one it started the daemon again. While the shutdown was open, 5.2 s, each start
  failed with 0xC000026B; the first try after the cancel worked, and the three
  consoles came back with their marks still in place.

*Linux and macOS, a restart of the service; macOS also a sign out and a
restart.* Linux is WSL2 with Ubuntu 22.04 and systemd 249; macOS is 12.7.6 on
Intel. In every row the daemon logged a clean stop, no console was marked ended before the daemon had gone, every screen was
saved, and every console came back with its conversation.

| Case | Consoles | Agents gone | Daemon gone |
| --- | --- | --- | --- |
| `systemctl --user restart`, `KillMode=mixed` | 3 | 2304 ms | 2356 ms |
| `systemctl --user restart`, no `KillMode` | 3 | 4 to 8 ms | 31 ms |
| `launchctl kickstart -k` | 3 | 80 to 131 ms | 136 ms |
| `launchctl kickstart -k`, again | 3 | 69 to 119 ms | 123 ms |
| Sign out of macOS | 3 | 0 to 1 ms after the daemon | first |
| Restart of the Mac | 3 | first, within 1 ms | 106 ms after the agents |

In the sign out and the restart, the screens were saved 13 to 54 ms before the
first process ended, and the consoles came back after the login.

*Linux, a reboot and a power off.* The computer was a container (podman, rootless)
that runs systemd 257 of Debian 13, with a user service that starts at boot. The
order in which systemd ends the services is that of a real computer. Two things
are not: the kernel does not restart, and the boot identifier stays the same, so
the rule for a record of another boot was not used. Each case had 3 consoles.

| Case | Agents gone | Daemon gone |
| --- | --- | --- |
| `systemctl reboot`, `KillMode=mixed` | first | 46 to 50 ms after them |
| `systemctl reboot`, no `KillMode` | first | 29 to 40 ms after them |
| `systemctl poweroff`, `KillMode=mixed` | first | 51 to 55 ms after them |

In each case the daemon logged a clean stop, no console was marked ended, the 3
screens were saved, and the 3 consoles came back with their conversations.

So `kickstart -k` is a clean stop: launchd sends SIGTERM. It started the new
daemon 8 to 9 seconds later, which fits the 10 seconds that launchd keeps
between two starts of a service.

*Many consoles that come back together*, from the restart or the start of the
daemon to the last console. The agents are stand-ins, so this is the time of
Ralphy only: a real agent takes longer, and most of the memory is its own.

| System | 10 consoles | 30 consoles |
| --- | --- | --- |
| Windows, after the daemon was killed | 0.5 s | 0.8 s |
| Linux, `systemctl --user restart` | 2.4 s | 0.9 s |
| macOS, `launchctl kickstart -k` | 8.6 s | not measured |

On Windows, 30 consoles without their agents used about 160 MB of private
memory: the daemon 75 MB, and a launcher and a `conhost` 3 MB for each console.

*The same with real agents.* Claude Code 2.1.358 with Haiku on Windows, one short
prompt in each console, after the daemon was killed. A console is ready when
Claude reports the start of its session.

| | 10 consoles | 30 consoles |
| --- | --- | --- |
| Every agent started | 0.6 s | 3.3 s |
| Every agent ready | 4.7 s | 16.8 s |
| Same conversation | 10 | 30 |
| Private memory of the agents | 2.0 GB | 6.1 GB |
| Private memory of Ralphy (daemon, launchers, `conhost`) | 59 MB | 166 MB |
| Processor until all are ready, mean | 98 % | 85 % |

An idle agent that comes back uses about 200 MB. The processor was fully used at
the highest point in both cases, so the agents wait for the processor, not for
Ralphy.

**D6, changed. The daemon must listen for the shutdown of Windows.** The agents
end first, so the rule of the amendment 2026-12-28 applies: #1589 is built. The
window has a level above the normal one; at the normal level the agents can end
before it hears anything.

**The automatic sleep and Codex.** A real Codex CLI 0.179.0 on Windows continued
after a restart of the daemon and got no new prompt. It sends no event before
the next prompt, so the blocker `unknown_state` holds it: with an idle time of 10
minutes it still ran after 14. It does not go to sleep by itself.

**D6, changed. After a cancelled shutdown, the tray starts the daemon again.**
The rule "when a shutdown is cancelled, the daemon marks ended each entry that
has no live session" is withdrawn: it needs a daemon that still runs and hears of
the cancel, and at a high level it has neither. Instead, on Windows:

- The daemon leaves a mark in its store when the window hears that the session
  ends. The next start of the daemon removes it.
- The tray runs at a low level, so it outlives a cancel. When the daemon is gone
  and the mark is there, the tray starts it, and tries again until a start works
  (ADR-0097 D5). A daemon that the operator stopped leaves no mark, and stays off.
- The automatic start (D13) brings the consoles back.
- *A limit.* Without the tray, the daemon stays off after a cancelled shutdown
  until somebody starts it. The conversations are kept.

**Considered option, added.** *A process of its own that watches the daemon.* It
would also serve the operator who does not run the tray. A cancelled shutdown is
rare and loses no conversation, so it is not worth one more process.

**Not measured.** A restart of a real Linux computer, with a new boot identifier.

**Compliance, added.**

- D6, 2026-12-28 (3): not checked by code: the measurements need a person who
  restarts the computer.

## Amendment 2026-12-30 — a peer starts the consoles of another desk

Changes D6, D10 and D13, and the two limits of the amendments of 2026-12-28: "this
daemon's desk only" and "only the daemon that has the desk starts its
consoles". The rules not named here stay. Issue #1621.

**Context.** A console that a page opens on a peer has its record on the desk of
the page's daemon. So the operator could not turn on Always on for it, and after a
restart of the peer it waited for a click. The peer already keeps all that a
start needs: the repo, the agent, the worktree and the conversation.

**D13, changed. A daemon starts the consoles that it hosts**, also those on the
desk of another daemon. It asks nobody: the other daemon can be off.

- *Order.* The consoles of its own desk, then those of other desks. In each
  group the Always on ones go first. The start queue, the guard against a crash
  loop and the switch of the automatic start are those of the daemon that hosts
  the console.
- *A console that was closed while the peer was off* starts, because the peer did
  not hear of the close. It ends when the peer gets the first list without it. The
  peer does this only for a console that it started by itself and that no list
  named since. A list can be older than a launch, so it never ends a console that
  the operator opened.
- *A desk whose daemon removed this host* sends no list any more. Its consoles
  go on and start again, until a person closes them here (ADR-0067, U2).

**D10, changed. The peer keeps which consoles are Always on.** The daemon that
has the desk sends it with the records of the amendment 2026-12-28 (2): every
minute, and at once when it changes. The last answer holds while that daemon
is off. The peer does not put such a console to sleep, and refuses to deactivate
it. A console that is Always on before its first launch is known to the peer
after a minute at the latest.

More than one daemon can have a record of the same console: a page takes a
console that it finds running onto its own desk. So the peer keeps the id of each
daemon that says Always on, and the console is Always on while one of them, or its
own desk, says so. A daemon speaks only for itself. When no desk is known for a
console, the peer keeps it for the daemon that says Always on.

The peer protocol version does not rise. An older sender does not name the Always
on consoles, and the peer then changes nothing. A peer says in `/api/about` that
it keeps them. The switch in the page is off for an older one and says to update
Ralphy there.

**D6, added. Whose restart concerns whom.**

| What restarts | Consoles in WSL on this computer | Consoles on another computer |
| --- | --- | --- |
| The daemon of Windows | go on | go on |
| Windows | end with it, and come back | go on |
| The computer or the daemon that hosts them | come back | come back |

The daemon of Windows wakes the WSL distro when it starts, as before (ADR-0052),
and the daemon there starts its consoles.

**What was measured on 2026-12-30** (a scratch service, 3 stand-ins for Claude
Code on the desk of another daemon, no other daemon running):

| Restart of the service | All consoles back | Same conversation |
| --- | --- | --- |
| Ubuntu 22.04 in WSL, `systemctl --user restart` | 0.4 s | 3 of 3 |
| macOS 12.7, `launchctl kickstart -k` | 8.3 s | 3 of 3 |

**A real restart of Windows, measured on 2026-12-30** (Windows 11 26300, Ubuntu
22.04 in WSL, the same scratch service and the daemon of the operator, one restart):

| Time | What happened |
| --- | --- |
| 19:05:06.0 | the service in WSL gets SIGTERM |
| 19:05:06.2 | its screens are saved, its 3 consoles are still marked active, and it has ended |
| 19:05:08 | the last sign of Linux |
| 19:05:24 | Windows starts |
| 19:06:11 | the service runs again; 1 s later its 3 consoles continue the same conversations |
| 19:07:42 | the daemon of Windows starts |

The 7 active consoles of the operator in WSL continued their conversations too.

So the daemon of Windows does **not** ask the WSL peer to save its consoles before
a shutdown: systemd in WSL already stops the daemon in order. The daemon in WSL
also started before the one of Windows, so in this restart something else started
the distro. The wake at the start stays for a computer where nothing else does.

*Not measured.* A shutdown that Windows forces, and a loss of power. A console is
marked active while it runs, so it comes back, but its screen is saved at a clean
stop and can then be missing or old.

**Considered options, added.**

- **The daemon with the desk asks the peer to start each console.** Nothing would
  start on a Mac while the Windows computer is off.
- **Keep a copy of the desk on the peer.** Two copies of one desk need a rule for
  each conflict. The peer needs one fact more than it has.
- **Put the consoles of a peer to sleep when the main computer stops.** An agent on
  another computer can go on working, which is why it runs there.
- **Before a shutdown, the daemon of Windows asks the WSL peer to save its
  consoles.** Dropped after the measurement above: nothing was lost without it.

**Compliance, added.**

- D6, D10, D13, 2026-12-30: not checked by code: behavior, pinned by the tests of
  the start, of the list, of the automatic sleep and of two daemons.

## Amendment 2027-01-01 — Copilot can continue

Changes D7 and adds to D22. The rules not named here stay. Asked by the
operator in #1489.

**Copilot CLI 1.0.129, Windows, Copilot Fusion.** Measured as the agents of
2026-12-22 were: a PTY, a new folder, and `taskkill /T /F` of the whole tree.
The resume flag is `--resume <id>`. Ralphy gives no id at launch:
`SessionStart` comes with the first prompt, with source `new`, or `resume` in
a resumed launch. Then `UserPromptSubmit` carries the same id.

| Case | Result |
| --- | --- |
| Tree ended right after a turn (3 runs) | continued; the last reply was there |
| Tree ended while the agent wrote | continued; the request was kept, the part written was not |
| Tree ended during a shell command | continued; the agent said the command had no recorded result |
| `/new` or `/clear` | no line at once; the next prompt gives the new id |
| Tree ended after `/new`, before a message | the old id continued |
| `/resume <id>` inside the agent | no line at once; the next prompt gives the other id |
| Resume from another folder | continued, in the folder of the session |
| A launch that never got a message | no id, so nothing to continue |
| Resume while the first process still runs | Copilot asks: resume anyway, or go back |
| Resume of an id it does not know | it ends with an error |
| A subagent | its lines carry `agent_id`, so they do not change the conversation |

A resumed Copilot showed its prompt in about five seconds.

**D7, changed.** Copilot can continue too, on Windows, Linux and macOS. Only
Windows was measured: as for the other agents, the platform part of Continue
is the end of the process tree. Cursor and Kimi stay disabled until their
measurements.

**D22, added.** Copilot reports a change inside the agent at the next prompt,
as agy and OpenCode do.

**Compliance, added.**

- D7, 2027-01-01: `Agent::can_continue` names Copilot, and the test of the
  continued launch pins its flag. The measurements are not checked by code.
- D22, 2027-01-01: pinned by the test of a Copilot conversation.

## Amendment 2027-01-02 — Grok Build can continue

Changes D7 and adds to D22. The rules not named here stay. Asked by the
operator in #1666; the agent is that of ADR-0114, which replaces Cursor.

**Grok Build 2.0.31, Windows and Linux (WSL).** Measured in a scratch daemon
with the real CLI. The model was a scripted one, and one case was repeated with
`grok-4.7`. Ralphy gives the id at launch with `--session-id <uuid>`, as for
Claude Code, and continues with `--resume <id>`.

| Case | Result |
| --- | --- |
| Deactivate, then Continue | continued on both systems; the next request held the first message. With `grok-4.7` (Windows), the agent gave back a number of the first message |
| The daemon ended by force, then Continue | continued on both systems |
| After each of the two | no process of the console was left running |
| Continue with an id the CLI does not know | the CLI does not end: it opens a new conversation, with its list of conversations on top. Its `SessionStart` names the new id, so the record moves to it, and it cannot continue until its first prompt |
| A launch that never got a message | the console asks first, and the next start opens a new conversation |
| A shell command in the background after the turn | the console stays `working`, so the automatic sleep does not end it |
| The process ended by force during a turn (`grok -p`) | continued; the request of the cut turn was kept |

- `SessionStart` has the source `new` in a new conversation and `load` in a
  continued one. It can come after the first `UserPromptSubmit`, so the prompt
  alone proves that a conversation can continue.
- A continued conversation keeps the plugin folder it was made with. So the
  folder is always the same one (ADR-0114 D13).

**D7, changed.** Grok Build can continue too, on Windows, Linux and macOS.
macOS was not measured: as for the other agents, the platform part of Continue
is the end of the process tree. Only Kimi stays disabled.

**D22, added.** In a folder that Grok Build does not trust, no hook runs. Ralphy
then sees no prompt, so it does not offer to continue that conversation.

**Compliance, added.**

- D7, 2027-01-02: `Agent::can_continue` names Grok, and the tests of the new and
  of the continued launch pin its two flags. The measurements are not checked by
  code.
- D22, 2027-01-02: pinned by the test of a Grok conversation.
