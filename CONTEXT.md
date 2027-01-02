# Ralphy

A global, in-place runner that works a repo's GitHub issue queue unattended on a
Claude subscription, committing each issue and handing back a branch to merge by
hand. Its triage vocabulary follows Matt Pocock's canonical roles — the full set
of five and Ralphy's stance on each is in [docs/triage-roles.md](./docs/triage-roles.md).

## Language

**ADE**:
The Agentic Development Environment that Ralphy serves in the browser, backed by
the daemon. Its product name is **Ralphy ADE**.

**Run**:
One invocation of the runner over a repo's queue.
_Avoid_: session (one issue's agent execution inside a run).

**Queue label**:
The label that puts an open issue into the run: `ready-for-agent`, or its synonym `AFK`.
_Avoid_: todo, backlog.

**Human label**:
The label that marks an issue as work for a human only: `ready-for-human`, or its synonym `HITL`.
_Avoid_: blocked, manual.

**Green**:
An issue whose execution finished cleanly, as opposed to one that stopped as blocked, timed out, stuck or at a usage limit.

**The cycle / close-on-green**:
The runner closing a green queue issue so that it leaves the queue, while the human still merges the branch.

**Review gate**:
An optional step after the verify gate and before close-on-green. In it, the _reviewer_ reads the issue, the plan and the diff, and answers _approve_ or _changes requested_. It can keep an issue from being green, but it can never make an issue green. One round of changes goes back to the executor; after that the issue stays open for a human. Not built yet (ADR-0077).
_Avoid_: code review, PR review (both are the human's review of the branch).

**Acceptance ledger**:
The per-issue list that pairs each acceptance criterion of an issue with a verdict (_verified_ or _review-only_) and the evidence behind it. It is the record of how the delivered work maps back to what the issue asked (ADR-0011).
_Avoid_: acceptance check (sounds like a gate), checklist.

**Evidence (close handoff)**:
What the runner writes onto a closed green issue beyond the close itself: the ticked criteria and a comment that gives each criterion its verdict and proof from the **acceptance ledger**.

**Run branch**:
The branch where a run's commits land: a new branch for the run, or the branch the repo is already on.

**Change set**:
A repo's working-tree changes as one ordered list of paths, each with its kind of change (modified, added, deleted, renamed, untracked or conflicted). It is Ralphy's single definition of a dirty working tree.
_Avoid_: diff, status, dirty list.

**Run folder**:
The folder `.ralphy/runs/<stamp>` that holds one run's logs. A run keeps the newest 50 of them (`runs.keep`) and deletes the older ones. A folder renamed away from its stamp is never deleted.

**Run artifact**:
A path under the repo-root `.ralphy/` folder, which Ralphy keeps out of the **Change set** by its own rule.
_Avoid_: ignored file.

**Ignored path**:
A path that the repo's own git ignore rules keep out of tracking. It is a fact of the local working tree, not of the **Forge**.
_Avoid_: hidden, excluded.

**Ignored mark**:
The sign the ADE file tree draws on an **Ignored path**.
_Avoid_: gitignore status.

**Sync status**:
Where a repo's branch stands against its upstream: the current branch (or commit, when detached), the upstream it tracks, and how far ahead or behind it is, as of the last fetch.
_Avoid_: sync, remote state, tracking info.

**Working-tree operations**:
The four acts on the **Change set** of one working tree: **stage**, **unstage**, **commit** and **discard**.
_Avoid_: add, index write, save, checkpoint, revert.

**Checkout**:
A second working tree of a repo that Ralphy created under `.ralphy/worktrees/`, on a branch of the same name. The operator sees it as a "worktree"; the registered tree is the **primary** (ADR-0063).
_Avoid_: "checkout" for switching a branch (that is a **branch switch**).

**Agent worktree**:
A working tree of a repo that an agent created by itself, not a **Checkout**. One inside the root of the **primary** is allowed; one outside it is a violation.
_Avoid_: stray worktree, foreign worktree.

**Adapter**:
The unit that holds everything specific to one agent CLI vendor, behind the core's agent contract (ADR-0002).
_Avoid_: driver, plugin, backend.

**Agent state**:
What the agent process of a **run** or a console is doing now: `working`, `waiting` (it needs the operator), `done` (idle at its prompt), or `unknown`. It is apart from the run's phase (ADR-0059, ADR-0085).
_Avoid_: status, activity, busy/idle.

**State source**:
Where an agent's state comes from: a file the vendor fills through a hook or a plugin that Ralphy gives at launch, or none (ADR-0059, ADR-0085). A console whose state source is not none and sends nothing is **silent**.
_Avoid_: hook status (that is one command), state provider.

**Phase roles (triager / planner / executor / reviewer)**:
The closed set of jobs an **adapter** fills on one issue: the _triager_ decides if the issue can enter the queue, the _planner_ writes the plan, the _executor_ carries out the plan and commits, and the _reviewer_ checks the executor's change with a fresh context. The reviewer is not built yet (ADR-0077). One-shot tasks (diagnose, draft, consolidate) are not phase roles.
_Avoid_: stage, role (overloaded with triage roles), agent type.

**Role artifact**:
A file that one **phase role** writes for the next one: the plan, the review findings, the handoff. Phase roles talk to each other only through role artifacts, at points the runner controls. They never send live messages to each other.
_Avoid_: message, note (an ADE **Note** is a different thing).

**Split run**:
A run whose **planner** and **executor** are different **adapters** (ADR-0009).
_Avoid_: mixed-vendor, planner override.

**Lead**:
The agent that plans and delegates work, and changes no file. The lead of a **run** decides which **chains** start, what is tried again and what is asked of the operator; the lead of a **squad** is the **squad lead**. Not built yet. (ADR-0111, ADR-0076)
_Avoid_: coordinator, orchestrator (Ralphy itself), tech lead, manager.

**Chain**:
Queued issues that a run works in series, in one checkout and on one branch, and that become one pull request. Issues linked by `## Blocked by` are always in one chain. Not built yet. (ADR-0111)
_Avoid_: lane, batch, group, stack.

**Goal**:
An issue in which the operator says what to build, for the **lead** to split into queued issues. Not built yet. (ADR-0111)
_Avoid_: epic, objective, PRD.

**Standing rule**:
An answer or a correction of the operator that the runner wrote down, in the operator's words, so that the **lead** decides the same case later without asking. Not built yet. (ADR-0111)
_Avoid_: memory, lesson, policy.

**Settings**:
The per-repo operator configuration that `ralphy config` reads and writes (ADR-0010).
_Avoid_: config (the subcommand), preferences, dotfile.

**Event sink**:
A consumer of the run's structured events, such as the console, the run log, the Telegram notifier or the CloudEvents sink (ADR-0019).
_Avoid_: exporter, webhook (the sink pushes; it exposes nothing), logger.

**Emitter identity**:
The attributes on every run event that tell one running Ralphy apart from another: the run id as the key, plus who, where and which version.
_Avoid_: instance id (the daemon's identity is a different thing), session id.

**Queue snapshot**:
The backlog of a repo as the runner judges it: each issue with its queue status, skip reason, blockers and position (ADR-0020).
_Avoid_: backlog dump, issue list (the forge's raw list, without judgment).

**Run snapshot**:
The live state of one **run**, which the run itself publishes and replaces as it changes. It is state, not a log (ADR-0047).
_Avoid_: run event, run log (the event sink's history), **queue snapshot** (the backlog, with no run), heartbeat, run history.

**Adapter support**:
The code that every **adapter** shares and that belongs to no single vendor: driving a headless child, reading the done and blocked sentinels, and placing skills where a vendor CLI finds them. It is the counterpart of an **adapter**, which holds what is vendor-specific (ADR-0002).
_Avoid_: shared runner, headless runner (no shared outcome runner exists), utils, helpers.

**Run deadline / per-issue budget / idle watchdog**:
The three separate clocks that bound a **run**. The **run deadline** is the wall-clock budget of the whole run, the **per-issue budget** is an optional cap on one issue, and the **idle watchdog** is the limit on how long an agent may make no progress (ADR-0038).
_Avoid_: "the timeout" (it could mean any of the three).

**Completion signals / Outcome classifier**:
The **completion signals** are the facts an **adapter** reads from the end of an agent session: done, blocked, limit, committed, timed out, exited cleanly, errored. The **outcome classifier** is the one vendor-neutral rule that turns those signals into the outcome of an issue (ADR-0023).
_Avoid_: completion protocol (that is the sentinel reading in **adapter support**), outcome mapping.

**Execution mode** (interactive vs headless):
How an **adapter** drives its vendor CLI: interactive, inside a terminal (PTY), or headless, as a program with no terminal. It is a concern of the adapter and of billing, never of the core (ADR-0002).
_Avoid_: -p mode, batch.

**Complexity routing**:
An optional **adapter** capability in which the planner judges how complex an issue is and picks the execution model from that judgment. It is a choice of model, unlike **effort**, which the operator sets.
_Avoid_: model selection (too broad), auto-model.

**Effort**:
How hard the agent reasons in one phase, set by the operator on one Ralphy ladder: `low`, `medium`, `high`, `xhigh`, `max`. Each **adapter** translates it into its vendor's own setting (ADR-0044).
_Avoid_: reasoning level (a vendor word), variant (OpenCode's word).

**Supervised session**:
A person following a running agent session live and able to step in, from a phone or an on-screen terminal. It is different from the **Human label**, where the agent never works the issue at all.
_Avoid_: HITL (reserved for the triage role), human-in-the-loop.

**Daemon**:
The resident mode of the `ralphy` binary (`ralphy daemon`): it starts runs and hosts **ADE sessions**, but a run's own loop never runs inside it. There is one daemon per environment; a WSL distro is its own environment (ADR-0032).
_Avoid_: service, server (it dials out), agent (reserved for vendor CLIs), instance id.

**Daemon identity**:
The three names of one **daemon**: a stable id that machines use, a unique name that people and models use, and an emoji avatar that is only for display (ADR-0032).
_Avoid_: hostname (a suggestion for the name, not the name), token (the credential is per daemon).

**First-run setup**:
The steps in the **ADE** that finish a new **daemon**: its name and avatar, the login factors, a first project and a first agent console. The daemon store records it as pending, then done (ADR-0102).
_Avoid_: onboarding, wizard (the shape of the page), baptism (only the name and the avatar).

**Setup code**:
The one-time secret that opens the **first-run setup** in a browser. It lives in a file only the operator's account can read and ends when the setup is done (ADR-0102).
_Avoid_: setup token, access token (the daemon's credential), invite code.

**Doctor**:
The check of one computer (`ralphy doctor`): which of the tools Ralphy runs (git, `gh` signed in, python, an agent CLI, lingering on Linux) are present, with the version found. It owns that list; `init` and `host add` read it from there (ADR-0056 §12).
_Avoid_: prerequisite, requirements check, preflight.

**Device**:
One browser profile on one machine that talks to a **daemon**, known by an ID the daemon issues in a signed cookie. It is a record for the **audit log**, never a credential (ADR-0074).
_Avoid_: client (also the HTTP client), fingerprint (computed in the browser), user (there is one operator), session (a login of a device).

**Device facts**:
What a page reports about its own browser, screen and machine, with what the daemon read from the request headers. Each fact keeps its source, because a page can report false facts (ADR-0074).
_Avoid_: fingerprint, telemetry (Ralphy sends nothing out), user agent (one of the facts).

**Audit log**:
The daemon's record, one line per event, of each login, logout, **device facts** report, request and command that changed state, with the **device** that sent it (ADR-0074).
_Avoid_: history (the **desk history** is a different thing), access log, event log.

**Login ID**:
The random name of one sign-in, carried in its session cookie, that the operator can end alone (ADR-0032 amendment of 2026-10-12).
_Avoid_: session (the cookie itself), token (the daemon's own secret), device (one browser profile).

**Scroll probe**:
A developer-only measure of how smooth each scroll of a console is: frame times and where the time went, one record per scroll in a file of the daemon. Only a build with the `scroll-probe` feature has it (ADR-0084).
_Avoid_: telemetry (nothing leaves the machine), metrics, profiler.

**Stall report**:
What a page sends its daemon when a read, a replay decode or a console waited past its deadline. The daemon writes it as one line in `daemon.log`, not in the audit log.
_Avoid_: crash report, telemetry (it goes only to the page's own daemon).

**Fleet**:
The set of **daemons** one operator commands through the **control plane**, across machines and environments. A Windows host and its WSL distro are two members of the fleet.
_Avoid_: cluster (no shared workload), farm.

**Local fleet**:
The **daemons** that the **local daemon** (the one serving the browser) reaches over its own loopback, with no **control plane** in the path. Each of the others is a **peer**, on the same machine through WSL or on another machine through a **peer tunnel** (ADR-0052).
_Avoid_: remote daemon (a peer on another machine is still a peer), master/slave or primary, mount, share, remote peer.

**Main daemon**:
The **daemon** of a **local fleet** that uses its own services for the **peers** that do not have them: it sends the Telegram messages of its peers (ADR-0085 D14), and it sends their **cloud copies** through its **storage provider** (ADR-0103).
_Avoid_: master, primary, leader, hub.

**Peer descriptor**:
The file a **daemon** writes into a **peer**'s store to announce itself: who it is, where to reach it, how to authenticate, and which protocol version it speaks. It is a claim, not a proof that the daemon is alive (ADR-0052).
_Avoid_: enrollment (the control plane's code exchange), service discovery, pairing.

**Nudge**:
A request, sent and not followed up, that an environment start its own **daemon**, for example asking a WSL distro to start the daemon's service. The daemon that nudges does not own the daemon it wakes (ADR-0052).
_Avoid_: spawn, launch (both mean a parent that owns the child), remote exec.

**Keepalive**:
An idle process that a Windows **daemon** holds in each WSL distro, so that WSL does not stop the distro where a **peer** runs. It keeps the distro open; it does not supervise anything (ADR-0052).
_Avoid_: watchdog, supervisor, heartbeat (nothing is checked or restarted).

**Peer tunnel**:
The `ssh` port forward a **daemon** holds for each **peer** on another machine, so that the peer answers on this machine's loopback (ADR-0067).
_Avoid_: control-plane tunnel (the connection to the hosted control plane), engine tunnel, connection, link, VPN.

**Peer key**:
The SSH key a **daemon** creates for its machine and uses for every **peer tunnel** it opens, encrypted with a passphrase that is a **sealed secret** (ADR-0067, ADR-0110).
_Avoid_: credential (the daemon's access token), password vault, keychain.

**Shared host**:
A machine where more than one person account can run its own **daemon** (ADR-0032, amendment of 2026-11-30).
_Avoid_: multi-user daemon (each daemon still serves one operator), server.

**Neighbor**:
The **daemon** of another account on the same **shared host**. It is not in the **local fleet**: the login page only links to it (ADR-0032, amendment of 2026-11-30).
_Avoid_: peer (a peer is in the operator's own fleet), sibling, instance.

**Forge**:
The service that hosts a repo's remotes, issues and labels. Today that is GitHub only; the neutral word names contracts that could face another forge later.
_Avoid_: provider (vague), host (used by **Emitter identity**), platform (the **control plane**'s word).

**Forge query**:
A read-only question the **control plane** asks a **daemon** about a repo's forge data (issues, an issue's thread, labels, branches), answered with the operator's own forge login. Its verbs use Ralphy's words, not the forge's (ADR-0032 §6).
_Avoid_: gateway, proxy, GitHub query, graph.

**Session store**:
A vendor CLI's own record on disk of every session it ran, whether a run or a person started it. It belongs to the vendor, which deletes old sessions on its own schedule.
_Avoid_: transcript (Claude's store only), logs, history.

**Interactive usage**:
The tokens spent in agent sessions that a person drives directly, outside any **run**, including **ADE sessions** and **supervised sessions**. It is found in the **session stores** and the **interactive usage files**, never in the ledger (ADR-0033, ADR-0104).
_Avoid_: invisible tokens, proxy capture, manual usage.

**Interactive usage file**:
An append-only file of **usage snapshots** that a daemon keeps for one repo, under `~/.ralphy/usage/interactive/`, so **interactive usage** outlives the vendor's **session store** (ADR-0104).
_Avoid_: interactive ledger, cache.

**Usage snapshot**:
One line of an **interactive usage file**: the totals of one vendor session at one moment. The last snapshot of a session is its total; snapshots are never summed (ADR-0104).
_Avoid_: delta, increment.

**Usage scan**:
A read of the **session stores**, from nothing each time and keeping no state, that answers how many tokens runs and **interactive usage** spent in one environment (ADR-0033).
_Avoid_: harvester (nothing runs in the background), proxy, telemetry, collector.

**Tokens**:
The one vendor-neutral token count every collection path produces: input, output, cache read and cache creation. The model is not part of it; it is recorded next to it.
_Avoid_: Usage (the old name), TokenBreakdown, reasoning as a fifth count, counts.

**Priced usage**:
An estimate in USD of **Tokens**, made each time a report is read, from the provider and model of the record and the price table. It is never stored (ADR-0034).
_Avoid_: cost (too generic), ghost cost (the vendor's own figure), stored cost.

**Plan quota**:
The limits a vendor puts on the account that its CLI is logged in to, as the share already used and the time each limit resets (ADR-0098).
_Avoid_: usage (that is **tokens**), usage limit (the event of a run that reaches a limit), credits.

**Quota reading**:
One read of a **plan quota** from a vendor CLI, with the time it was taken (ADR-0098).
_Avoid_: usage scan (a count of **tokens**), sample, poll.

**Delivery (entrega)**:
One issue, seen as the unit that project spend is divided by. Its cost is the run spend on that issue across every attempt and every run.
_Avoid_: run (a run works many deliveries), PR or branch (the hand-off, not the unit), task, ticket.

**Retry burn**:
The part of a project's spend that bought no **delivery**: the spend of the attempts that did not succeed.
_Avoid_: waste, overhead (that is **interactive usage**), failure rate (counts attempts, not money).

**Unpriced volume**:
The tokens a spend total could not price, shown beside the total so that the total reads as a lower bound. It is either tokens of a model the price table does not know, or tokens of a ledger line that never recorded its model.
_Avoid_: `$0`, missing cost, untracked (the tokens are tracked; only the price is missing).

**Model recovery**:
Finding the model of a ledger line that never recorded one, from the vendor **session store**, without changing the ledger (ADR-0053).
_Avoid_: backfill, migration (both mean writing to the ledger), correction.

**Project identity**:
The name that joins one project's data across clones, machines and people:
`owner/repo` from the forge remote, or `path-<hash>` before a remote exists.
It can change once, when a remote appears or is renamed (ADR-0008 D7).
_Avoid_: repo key, project id (it is not fixed).

**Repo registry**:
The list of repos one **daemon** can act on, each keyed by its **repo id**,
with its **project identity** and its path on disk as details that can change.
(ADR-0036)
_Avoid_: workspace list, auto-discovery (nothing scans the disk).

**Repo id**:
The fixed name of one entry in a **repo registry**; it never changes while the
entry lives. A repo ref names a repo in the fleet as `[<daemon>/]<repo id>`.
_Avoid_: repo key, registry key, slug (the forge's name).

**ADE session**:
An interactive agent CLI session that a **daemon** hosts and a person drives
from a browser terminal, on the daemon's own machine. No run is involved; it
belongs to the daemon, not to the browser connection. (ADR-0051)
_Avoid_: remote shell (only the free-console kind), terminal (the widget, not
the session), remote session, spectator mode.

**Socket channel**:
A numbered stream inside the one WebSocket a page holds to its **daemon**: a
console, a subscription (tree, runs, changes, containers or machine) or a spawned
command. Channel 0 is the socket itself. Not the release **Channel**. (ADR-0082)
_Avoid_: connection, pipe, sub-socket.

**Free console**:
An **ADE session** that runs a shell, or one command line the operator
typed, instead of an agent CLI.
_Avoid_: remote shell.

**Shell probe**:
The check that starts a shell program on this machine and confirms that it
runs a trivial command. A shell that is present but blocked by a policy
fails it.
_Avoid_: shell test, shell detection (finding a program on the path is less).

**Shell environment**:
The variables the operator's own login shell ends with (on Windows, the
user and system variables in the registry), which the daemon gives to
the consoles, agent sessions, runs and verbs it starts. (ADR-0032)
_Avoid_: login env, profile env.

**Idle (console)**:
The condition of an agent console that had no turn and no input for the
whole idle time and that no **idle blocker** holds. It is what the daemon
observes, not a state. (ADR-0083)
_Avoid_: inactive (that is the state that follows), dormant (the page's
renderer), asleep.

**Active console**:
An **ADE session** whose process runs. (ADR-0083)
_Avoid_: live, running (of a run), awake.

**Automatic sleep**:
The setting of a daemon, and what it does: the daemon **Deactivates** each
**idle** console after the chosen time. The ADE shows Deactivate as "Sleep",
so the operator reads "sleep" here; code and docs say Deactivate for the act.
_Avoid_: auto-suspend, timeout, hibernation

**Inactive console**:
A console with no process that stays on the desk until the operator closes
it, whatever stopped it: a **Deactivate**, an exit, a daemon restart or a
crash. Its conversation may be able to **Continue**. (ADR-0083)
_Avoid_: idle (the condition, not the state), suspended, hibernated, sleeping,
closed, placeholder.

**Deactivate**:
To end the processes of an active agent console, one or many at once, and
keep its conversation. The opposite of **Continue**. (ADR-0083)
_Avoid_: suspend, hibernate, sleep, put to sleep, close, end (that ends the
console's processes for good).

**Continue**:
To start the agent of an **inactive console** on the same conversation: a
click in it, or `ralphy console continue`. (ADR-0083)
_Avoid_: reactivate, wake (reserved for a sleeping **peer**), resume (see
**Resume**), restore (the desk history), thaw.

**Start new**:
To start a new conversation in the same console, active or inactive. The ADE
shows it as "New conversation"; its "Start" turns on an **inactive console**,
by **Continue** or by Start new. (ADR-0083)
_Avoid_: relaunch, restart (of the daemon).

**Always on**:
A setting of an agent console that says it must always run: it is never
**Deactivated**, and the daemon starts it by itself when the daemon starts.
(ADR-0083)
_Avoid_: pinned (the stage's origin is what is pinned), keep alive, locked
(see **Locked**).

**Automatic start**:
What a daemon does when it starts: it starts each **Always on** console, and
**Continues** each agent console that was active when the daemon stopped, also
those that a page of another daemon opened on it.
(ADR-0083)
_Avoid_: restore (the desk history), resume (see **Resume**), relaunch,
autostart (of the daemon at login).

**Idle blocker**:
A named reason that keeps the daemon from making an idle console
**inactive** by itself, such as an agent in a turn, a **work process** or
text that was not sent.
(ADR-0083)
_Avoid_: lock, exemption, keep-alive.

**Process registry**:
The record, in each **daemon**, of the processes that belong to each
**ADE session** and what they cost, kept through one container per
console. (ADR-0088)
_Avoid_: task manager (the view in the ADE), process table (the
operating system's), custody record (the file that survives a daemon
restart).

**Container mode**:
How a **daemon** holds a console's processes: `job` (a Windows job object),
`cgroup` (a delegated Linux cgroup) or `process-group` (no container). (ADR-0088)
_Avoid_: sandbox, isolation (no security boundary is meant).

**Container engine**:
A program on a host that runs engine containers: Docker (Linux or Windows
containers), Podman, or WSL containers. (ADR-0105)
_Avoid_: runtime, Docker (one engine of several).

**Engine container**:
A container that a **container engine** runs. The ADE calls it a
container. Not the container of a console's processes (**Container mode**).
(ADR-0105)
_Avoid_: container, where the console's process container is also near.

**Compose project**:
The engine containers, networks and volumes that carry the same compose
project label, with or without the compose file. (ADR-0105)
_Avoid_: stack, service group.

**Ephemeral console**:
A **free console** that the desk does not keep, that is never started
again, and that ends when its tab closes or after 15 minutes with no page
attached, such as the shell of an engine container. (ADR-0105)
_Avoid_: temporary console, one-off console.

**Engine removal**:
One removal of **engine containers**, or of their volumes or networks, that a **daemon**
runs to its end on one **container engine**, with its progress and its result. (ADR-0105)
_Avoid_: cleanup, prune, removal job, background task.

**Engine tunnel**:
A child process of a **daemon** that carries the Docker Engine API between
the daemon and the **container engine** inside a WSL containers session.
(ADR-0105)
_Avoid_: tunnel alone (a **peer tunnel**, a **control-plane tunnel** and a
dev tunnel are other things), bridge, proxy.

**Load sample**:
One read of the CPU and memory of each running **engine container** of a
**daemon**. (ADR-0105)
_Avoid_: load cycle, cycle (taken by close-on-green), poll.

**Memory state**:
How short of memory a **daemon**'s machine is: normal, low or short, and
which resource is short (physical memory, commit or swap). The resource
warning and the hibernation trigger both read it. (ADR-0107)
_Avoid_: memory pressure (the name of one input on each system), memory alert.

**Work process**:
A process that an agent started during a turn and that still runs after the
turn ended, such as a dev server or a watcher. Its console is not idle.
(ADR-0088)
_Avoid_: background job, child (an MCP server is a child too, and it is part
of the agent).

**Custody record**:
The file under the daemon's store that lists each console the daemon hosts,
with its root process and its saved screen, so a restarted daemon can end the
orphans and show each console as it was. (ADR-0083)
_Avoid_: process registry (that is the live record), session list.

**Start queue**:
The one queue in the daemon that every console start waits in. At most two
starts run at once, and a console the operator clicked goes first. (ADR-0083)
_Avoid_: launch lock, record claim (that joins a live session).

**Console survey**:
The observe-only record, one line a minute per console while the operator
turns it on, of each console's processes, memory and idle time. It is read
before the hibernation trigger is built. (ADR-0083)
_Avoid_: telemetry (nothing leaves the machine), metrics.

**Background task**:
A subagent or a shell command that the vendor reports as still running after
the lead's turn ended. Its console stays `working`. (ADR-0085)
_Avoid_: background job, async agent.

**Writer slot**:
The right to type into an **ADE session**, held by one browser client at
a time. The other attached clients are **watchers**: they see the same output
and cannot type. (ADR-0051)
_Avoid_: slot without a qualifier (the **Slot (secondary pane)** is a
different thing), spectator mode.

**Session size**:
The one size, in rows and columns, of an **ADE session**'s PTY. The
writer sets it, and the daemon announces it to the writer and every watcher.
(ADR-0079)
_Avoid_: terminal size, window size (the size of a box in the page).

**Screen snapshot**:
The screen of an **ADE session** as the daemon's terminal emulator holds
it, written as escape sequences for one terminal frame. A reattach gets it in
place of the raw bytes. (ADR-0079)
_Avoid_: scrollback replay, ring (the raw bytes the daemon also keeps).

**Clipboard drop**:
The file that an image pasted into an **ADE session**'s terminal becomes:
a run artifact under the repo's `.ralphy/`, whose path is pasted into the
prompt. (ADR-0055)
_Avoid_: upload (a different feature), attachment (the CLIs' own word),
clipboard bridge (rejected).

**File upload**:
A file from the operator's computer that the ADE writes into a folder
of the file tree, sent to the daemon in parts. (ADR-0036)
_Avoid_: attachment, import, clipboard drop (the pasted image).

**File encoding (of an ADE read)**:
The text encoding the daemon used to decode a file the ADE opened, and
that a save of the same file uses again. UTF-8 is Ralphy's own encoding; any
other encoding is one a file already had. (ADR-0036)
_Avoid_: charset (the HTTP word), code page (one kind of encoding),
auto-detect (rejected).

**File viewer**:
The read-only pane of a canvas tab that shows a file it does not edit: an
image, a PDF, a document, a sheet, a media file, a font or an archive. It
reads the **file bytes**; the editor reads the decoded text. (ADR-0091)
_Avoid_: preview (the HTML document with scripts, ADR-0089), player, reader.

**File bytes**:
The raw bytes of one file of a checkout, or one range of them, as the daemon
stores them on disk, with no decoding and no save state. (ADR-0091)
_Avoid_: blob (a git object), download, raw read.

**Unencodable**:
A save the daemon refuses because a character in the text cannot be written in
the encoding the save named. (ADR-0036)
_Avoid_: lossy save, transcoding error.

**Canvas / Consoles tab**:
The **canvas** is the central, tabbed region of the ADE. Its first tab,
the **Consoles tab**, is fixed and holds the console windows; every other tab
is an open file or a **daemon view**. (ADR-0037)
_Avoid_: view, page, screen; "main tab" for the Consoles tab; Agents tab;
panel or accordion for a sidebar view; dashboard, modal or overlay for a
daemon view.

**Tray**:
The icon of `ralphy tray` in the system tray: it starts the **daemon**, shows
whether it runs, opens the ADE in a window, and stops the daemon on
Quit. (ADR-0097)
_Avoid_: tray app, system tray agent.

**Daemon view**:
A canvas tab that shows a document the daemon serves, with no file behind it
and nothing to save, such as the Spend tab. (ADR-0037)
_Avoid_: dashboard, modal, overlay.

**Operator message**:
A short message the ADE shows the operator, in one of four forms: a
confirm (a question with two answers), a notice (one OK button), a toast (a
short text at the bottom of the page, with one action or none), or a flash
(a line of text in a panel). A toast and a flash go away by themselves.
(ADR-0073)
_Avoid_: notification (the operating system's), alert, popup (the **detached
fence**'s window), event (a `workbench:*` event is a different thing).

**Stage / viewport**:
The **stage** is the plane on the **Consoles tab** that the console windows,
**fences** and **cards** live on. The **viewport** is the fixed box the
operator looks at the stage through, and moving it is a **pan**. (ADR-0051)
_Avoid_: canvas (the tabbed region one level up), zoom, clamping or refitting,
infinite canvas (the stage is finite).

**Fence**:
A named rectangle on the **stage** that gives a region of the plane a meaning,
such as "backend" or "planning". It is part of the **desk layout** and is
never bound to a project. (ADR-0051) A fence is also a **squad**: the agents
in one fence may send live messages to each other. An agent outside every
fence gets messages only from the operator. The squad part is not built yet.
_Avoid_: group, zone, region, container, swimlane, project fence, team.

**Duty**:
The job the operator gives one agent console in a **fence**, such as squad
lead, reviewer or tester. A duty has a _charter_ (the text the agent gets when the
console starts) and a _description_ (one line the other agents in the fence
see), and starts from a template. A duty belongs to the console, like the **console name**. A fence has
at most one **squad lead**. Not built yet.
_Avoid_: label (a forge label), role (a **phase role** is the unattended
mode's closed set), persona, mode.

**Squad**:
The agents whose consoles are in one **fence**, working together. Not built
yet. (ADR-0076)
_Avoid_: team, group, board (the Board panel shows issues).

**Squad member**:
One agent console in a **squad**. It has a name that no other member has, an
animal as its avatar, and a **duty**. Not built yet.
(ADR-0076)
_Avoid_: participant, user, handle.

**Squad lead**:
The **squad member** whose **duty** is to plan and delegate. It is the first
to hear that the squad is stuck, and a squad has at most one. Not built yet.
(ADR-0076)
_Avoid_: coordinator, manager, owner.

**Squad panel**:
The part of the ADE that shows one **squad**: its members and its **squad
chat**. Not built yet.
_Avoid_: timeline, inbox, board.

**Squad chat**:
The one conversation of a **fence**, kept by the daemon, between its members
and the operator. An agent reads it through a tool, each message marked with
its author; only the daemon marks a message as the operator's. It is the one way agents in
a squad talk, whatever their vendor. Not built yet.
_Avoid_: channel (the release **Channel** and the **socket channel**), room,
log, letter.

**Squad message**:
One entry in a **squad chat**, written by a member, the operator or the
daemon, with one _intent_: inform, ask for a reply, ask for a result, give a
result, or withdraw a request. It never changes, and a reply to it starts or
continues its _thread_. Not built yet. (ADR-0076)
_Avoid_: message without a qualifier (an **operator message** is the ADE's),
letter, mail, post, note (a **Note** is the operator's document).

**Mention**:
The name of a **squad member** in a **squad message**, as one that the message
is for or as one only named in the text. A reply also mentions the author of
the message it answers. Each mention is unread, delivered or
read; until then it is an _unread mention_. Not built yet. (ADR-0076)
_Avoid_: address, tag, ping.

**Squad request**:
A reply or a result that one **squad member** owes, opened by a **squad
message** that asks for it. It closes on that member's answer, or when the
author or the operator withdraws it. Not built yet. (ADR-0076)
_Avoid_: wait, task, assignment, ticket, request without a qualifier (an
**attention request** is the operator's).

**Squad alert**:
A fixed text that Ralphy writes into an agent's session to say that a
**squad message** mentions it. It never carries the message's content. Not
built yet. (ADR-0076)
_Avoid_: doorbell, notification (the operating system's), ping, nudge (a
**nudge** wakes a daemon).

**Status note**:
One line an agent in a **fence** keeps about what it is doing now, read by
the other members and shown on its console. The squad lead's note is longer: it is
the squad's plan. Not built yet. (ADR-0076)
_Avoid_: presence, announcement, status line (Claude's own), status (the
agent state).

**Squad rule**:
Who may see and write to whom inside one **squad**: _open_ (everyone) or
_through the lead_ (members may mention only the lead). Not built yet.
(ADR-0076)
_Avoid_: talk policy, mode (the **operating mode**), topology, permissions.

**Console token**:
A secret the daemon gives one agent console in a **fence** when its session
starts. It tells the daemon which console is calling, and it opens only the
squad's tools for that console's fence. It dies with the session. Not built
yet. (ADR-0076)
_Avoid_: daemon token (the access token of the whole daemon), session
token, API key.

**Attention request**:
One thing a human must decide now, such as an agent waiting for an answer,
a **run** that ended blocked or was reaped, a **silent** console, or a stuck
squad. The daemon works out the list of attention requests from
their sources; one ends when its source ends, or when the operator clears
it. (ADR-0085)
_Avoid_: alert, notification, inbox, task.

**Operating mode (unattended / supervised)**:
The two ways agents work in Ralphy. In _unattended_ mode, a **run** works the
queue: the runner moves an issue between **phase roles**, and the roles talk
only through **role artifacts**. In _supervised_ mode, the operator puts agent
consoles in a **fence** and runs the work; the agents in that fence may send
live messages to each other.
_Avoid_: AFK mode (AFK is a **queue label**), autopilot, manual mode.

**Locked**:
The state of a console window or a **fence** that the operator pinned in
place, so it cannot be moved or resized. It is part of the **desk layout**.
(ADR-0050, ADR-0051)
_Avoid_: pinned (the stage's origin is what is pinned), frozen, read-only (the
console stays live), maxlock (unrelated).

**Focused fence**:
The one **fence** a browser client is working in: the fence that a new
console opens inside. It is per client and is not part of the **desk
layout**. (ADR-0051)
_Avoid_: selected fence, active fence, current fence.

**Detached fence**:
A **fence** whose consoles one browser tab shows in a separate popup window,
for example on a second monitor. The fence stays on the stage, and the daemon
and other browsers do not see the detach. (ADR-0051)
_Avoid_: popped-out or floating fence, undocked, mirrored fence.

**Note**:
A markdown document the operator writes for themselves, stored as one `.note`
file in a **checkout**. The file is opaque to an agent that reads by accident,
but it is not secret. (ADR-0064)
_Avoid_: sticky or post-it (that is the **card**'s look), memo, review note
(an annotation on a diff, ADR-0061), secret or encrypted.

**Vault**:
One encrypted file, `.ralphy.vault` at the root of a **checkout**, that keeps
copies of files that do not go into git. Ralphy writes it and keeps it out of
git; its **cloud copy** is the copy that leaves the host.
_Avoid_: secret store, keychain, backup, safe.

**Vault entry**:
One file kept in a **vault**: its path on the daemon's host (relative to the
checkout, or absolute when outside it), its current content and a few
earlier versions.
_Avoid_: secret, item, record.

**Vault secret**:
A named record of the project the operator keeps in a **vault** with no file
on disk, such as an API key or the login of a service the project uses. It
holds one or more fields that the operator names; each field is text (shown)
or hidden (masked until the operator reveals or copies it). A command can
run with the hidden fields in its environment, and their values are masked
in its output.
_Avoid_: password, credential, key (the vault's own key).

**Vault profile**:
A named list of **vault secrets** that a command gets as environment
variables when it runs with that profile, such as `dev` or `prod`. The
profile `dev` always exists and is used when a command names none.
_Avoid_: environment, config, profile alone (a browser profile is another thing).

**Vault id**:
A random id made with a **vault** and kept in its plain header. It travels
with the file, so the same vault has the same id in every clone and on every
host; its **cloud copy** uses it (ADR-0103).
_Avoid_: repo id (per daemon registry), project identity.

**Sealed secret**:
A secret of the daemon's store, such as the daemon token or the identity of
an open **vault**, kept encrypted with the **store key**, so a copy of the
file does not open on another host (ADR-0109).
_Avoid_: vault secret (a record the operator keeps in a vault), encrypted file.

**Store key**:
The one key of a daemon's store that encrypts its **sealed secrets**. It is
protected for this host, by the operating system where it can (ADR-0109).
_Avoid_: master key, vault key, the vault's identity.

**Protection level**:
How the store of one **daemon** protects its **sealed secrets**: system,
this machine, or owner-only. A Windows daemon and the WSL daemon on the same
machine can have different levels (ADR-0109).
_Avoid_: security level, trust level (trust zones are ADR-0072's), seal level.

**Cloud storage**:
The capability that keeps copies of Ralphy's files in an account the operator
owns outside the machine, so that another daemon can read them back. Any
feature may use it; each feature sends bytes it has already protected.
_Avoid_: backup, sync, cloud store (the **store** is the daemon's folder).

**Storage provider**:
The outside product that holds the files of **cloud storage**, such as Google
Drive. A daemon has at most one connected at a time.
_Avoid_: backend, remote, bucket.

**Cloud space**:
The part of **cloud storage** that belongs to one feature, such as the space
of the **vault**s. Ralphy lays out the files inside it, so that it can find
them again to send or restore.
_Avoid_: folder, bucket, namespace.

**Cloud copy**:
One file kept in a **cloud space**, with its own id and a label that names
where it came from (project, host, date). The operator may restore it into
any **checkout**, not only the one that sent it.
_Avoid_: backup, snapshot, remote file.

**Card**:
A **note** shown on the **stage**. The card is its place in the **desk
layout**; the content stays in the note's file. (ADR-0064)
_Avoid_: note window (a window belongs to a session), widget, tile.

**Card on top**:
A **card** the operator took off the **stage** for a while, so that it floats
in front of the console windows. Its place on the stage stays as a **shadow**.
(ADR-0064)
_Avoid_: note on top (the file does not move), floating card, pinned note,
detached note (detach is the fence's popup).

**Shadow**:
The place on the **stage** of a **card on top** or of a console in its own
tab, kept while that thing is shown elsewhere. It is a member of its fence and
moves with it; a click on it goes to the thing. (ADR-0064, ADR-0037)
_Avoid_: ghost, placeholder (a console window with no session), preview.

**Slot (secondary pane)**:
The canvas's one optional second pane, beside the active tab. It holds a
**pin** (another open tab) or a **mirror** (the same code tab in a second
editor), and it is part of the **per-client view**. (ADR-0037)
_Avoid_: split editor, editor group, second tab, writer slot (a different
thing).

**Columns**:
A maximized console and the consoles the operator opened beside or below it,
shown as columns of equal width that fill the **viewport**. Each console in a
column is a **row**. It is part of the **per-client view**. (ADR-0051)
_Avoid_: split view, split (a **split run** is a different thing), focus mode
(a **focused fence** is a different thing), tile (the fence's arrange verb),
group, editor group, pane without a qualifier; a terminal's cols or rows.

**Console name**:
The name a person reads for one console window, such as `fincal #1` or
`backend`. It belongs to the console, not to the session, and it is not an
identity. (ADR-0066)
_Avoid_: title, session name (that dies with the session), alias, tag, label
(the agent or command shown beside the name).

**Shown fact**:
A fact the ADE shows whose owner is outside the browser, such as the
session list, the **desk layout**, the branch or the board. The browser holds
only the last value it read; a new tab on another device shows the same shown
facts, but may show a different **per-client view**.
_Avoid_: ADE copy (copy means UI text), server state (the daemon is not a
server), cache, read model, state without a qualifier.

**Per-client view**:
What one browser profile was looking at in the ADE: where the view sits
on the **stage**, the open file tabs, the **slot**, and the consoles open as
**columns**. Its owner is the browser, not the daemon, so two devices can show
different per-client views of the same **desk layout** (ADR-0051).
_Avoid_: browser desk, geometry store, session state.

**Desk layout**:
The daemon's record of which console windows were open on the **Consoles tab**,
with each window's repo, agent, kind, place on the **stage** and state. It is
what the ADE restores when a page opens (ADR-0050).
_Avoid_: workspace (that is the **viewport**), geometry store, browser state.

**Desk change**:
One change a page sends to the **desk layout**: create, set some fields of,
or remove one window, fence or note card, or select or clear a project's
checkout. The daemon applies them in the order they arrive (ADR-0050).
_Avoid_: patch, delta, diff, desk upload (that is the whole request).

**Desk history**:
The last 50 versions of the **desk layout** that the daemon keeps, so the
operator can restore one, or save it as a file (ADR-0050).
_Avoid_: backup, snapshot (that is a **Run snapshot** or a **Queue snapshot**), undo.

**Key bar**:
The row of keys under a console window that supplies the keys a tablet's
on-screen keyboard does not have, such as `esc`, `tab`, `ctrl` and the arrows.
It is a way to type into the console, not a menu.
_Avoid_: toolbar (it types, it does not command), soft keyboard (that is the
operating system's).

**Resume**:
Reconnecting a page's connections to the daemon after the browser suspended the
page, for example on a tablet. It is about this page, not about another machine.
_Avoid_: wake (reserved for a sleeping **peer**), reconnect (the mechanism, not
the trigger).

**Adapter roster**:
The daemon's list of the **adapters** it can launch, with whether each vendor
CLI is present in that daemon's environment. The ADE's console menu is
built from it (ADR-0052).
_Avoid_: agent list, capabilities (availability is presence in one
environment, not a capability model).

**Seed**:
Made-up data that exists only so the static demo of the ADE, opened as a
file with no daemon, has something to show. It is never real data and never a
fallback for a daemon that did not answer.
_Avoid_: mock, fixture (a fixture is a test input), fallback (it is never one).

**Control plane**:
The planned single web application where the **fleet** meets: it receives run
events, relays **control-plane tunnels**, answers the Telegram commands, and
shows the fleet with browser terminals. It is not built yet (ADR-0032).
_Avoid_: dashboard (it commands, not just displays), relay (one of its roles),
events platform (subsumed).

**Control-plane tunnel**:
The one lasting outbound connection each **daemon** holds to the **control
plane**, carrying console streams, commands and a presence signal. It carries
only interactive traffic, not run events (ADR-0032).
_Avoid_: webhook, event channel (that is the sink), gateway (the daemon is not
a server), peer tunnel, engine tunnel.

**Blocked by / dependency gating**:
The other issues an issue names in its `## Blocked by` section as work that must
be done first. An issue with an open blocker waits for a later run (ADR-0045).
_Avoid_: depends-on, prerequisite, stop-before (that is flow control, not a
dependency).

**stop-before**:
A fixed control label on one queued issue that ends the run just before that
issue. It controls the flow of the queue; it is not a triage role (ADR-0001).
_Avoid_: pause, hold, breakpoint.

**Cooperative stop**:
An operator's request that a live **run** end where it is, which the run itself
carries out. The issue in flight stays open (ADR-0054).
_Avoid_: kill (nothing is signalled from outside), abort, cancel, interrupt,
pause (that is **stop-before**).

**Init / onboarding**:
The interactive command, `ralphy init`, that prepares a repo so that
`ralphy run` can work it: environment checks, files, **labels**, skills, and
issues made from an existing backlog (ADR-0012).
_Avoid_: setup (taken by the setup-pocock skill), bootstrap, scaffold (only one
stage of init).

**Repo diagnosis**:
The read-only first agent pass of **init**: a report of what the target repo
already has, such as a backlog, agent skills, domain docs and a remote. It
fills in the defaults of the init questions (ADR-0012).
_Avoid_: scan, audit (reserved for security and review), analysis.

**Changelog fragment**:
The one file a pull request adds to say what its change means to a user, with a
`kind` from a closed set and a short sentence that names the capability. It is
the only release text a person writes (ADR-0056).
_Avoid_: changelog entry (that is the folded output), release note (the whole
body), news file, towncrier fragment.

**Read deadline**:
The time a read of the page may wait for its answer. At the deadline the read
fails and shows as failed, so one answer that never comes cannot hold the page.

**Update job**:
The work a **daemon** does to bring one or more computers to its own version of Ralphy, one after the other, with a result for each (ADR-0067).
_Avoid_: rollout, deployment, sync, auto-update (the operator always asks).

**Release watch**:
The daemon's read of Ralphy's published releases, which tells the ADE
whether the running build is behind, level with, or ahead of the newest
release (ADR-0056).
_Avoid_: update check, auto-update (nothing is ever unattended), telemetry
(nothing is sent), version ping.

**Channel**:
The stream of releases a Ralphy follows when it looks for a newer one: `rc`,
which includes release candidates, or `stable` (ADR-0056).
_Avoid_: track, branch (taken by git and by the **run branch**), ring, stream.

**Wording catalog**:
The one source of the text Ralphy shows about the facts it knows, on every
surface: the CLI, the console, the ADE and the notifiers. It is English
only.
_Avoid_: copy (that word is the ADE's text only), i18n (there is no
second language), message catalog (an **operator message** is a form, not a
text).

**Text domain**:
One part of the **wording catalog**, owned by the component that owns the
facts it describes, such as `run`, `forge` or `files`. A text domain is never
a surface: there is no `cli` or `workbench` text domain.
_Avoid_: domain alone (it also means the DDD domain), namespace.

**Wording**:
One text of the **wording catalog**. A _value wording_ is the text, icon and
plain-text fallback of one value of a closed set; an _event wording_ is a
sentence that tells an event; a _failure wording_ is the text of a **failure
code**.
_Avoid_: label (a **queue label** is a GitHub label), copy, string.

**Failure**:
A failure the operator reads: a **text domain**, a **failure code**, the
details of this occurrence (such as the `cause` that git or gh printed), and
the English text already filled in.
_Avoid_: error (the developer's diagnostic chain, written to the log),
reason (the **queue snapshot** has a skip reason), problem.

**Failure code**:
The stable name of one kind of **failure** inside its **text domain**. A
published failure code never takes a new meaning.
_Avoid_: reason, error code, status.

**Workflow rule**:
A rule of the guard that exists because a run's orchestrator owns the branch, the push and the pull request: `git push`, a **branch switch**, `git worktree`, and a `gh pr` verb that writes. In a console, the operator may turn these rules off, and in a run only the one for `git push` (ADR-0093).
_Avoid_: soft rule, git rule.

**Safety rule**:
Every rule of the guard that is not a **workflow rule**. No setting turns a safety rule off (ADR-0093).
_Avoid_: hard rule, deny rule (both groups deny).

## Relationships

- The **queue** is the open issues that carry a **queue label**, in ascending
  issue number. A **human label** issue is never in it.
- A **green** queue issue is closed by the runner (**the cycle**); a non-green
  one stops the run and hands back the **run branch**.
- A **stop-before** issue stops the run before itself; a **cooperative stop**
  stops it wherever it is. Same word, different things.
- A **blocked-by** issue with an open blocker is skipped, not stopped; later
  issues still run.
- Closing a green issue writes its **acceptance ledger** back as **evidence**,
  without changing what makes it **green**.
- The core asks an **adapter** to work an issue and receives an outcome. The
  **execution mode** lives inside the adapter, never in the core.
- A **daemon** launches runs but never contains them. A run started by hand is
  the same run as one the daemon started.
- A **run snapshot** says what is happening now; the **event sink** says what
  happened. Neither is derived from the other.
- An **ADE session** involves no run; a **supervised session** watches
  one. The tokens either one spends are **interactive usage**.
- A **delivery** is one issue; **retry burn** and **unpriced volume** are read
  beside the spend of deliveries, never folded into it.
- A **shown fact** has its owner outside the browser; the **per-client view**
  is owned by the browser.
- A **changelog fragment**'s kind, not the version number, decides how the
  **release watch** presents a release.
- A **failure** is what the operator reads; the error chain behind it is what
  the developer reads in the log. Every surface shows the same **wording** for
  the same fact, because it reads it from the fact's **text domain**.
- A fact is named at one of three levels. The **project identity** joins data
  across machines and people: spend, events, the **forge**. The **repo id**
  names a repo on one **daemon**: its path, **checkouts**, runs and consoles.
  A window of the **desk layout** and a **fence** have their own ids, and
  every fact of a **squad** is named by them.
- References go one way: a **fence** holds windows by their place on the
  stage, a window names its repo by repo id, and the repo id leads to the
  **project identity**. A squad fact never stores a repo id or a project
  identity; it reads them through the window.
- A **fence** is never bound to a project: one **squad** can hold agents of
  different repos and different daemons.

## Flagged ambiguities

- "AFK" and "ready-for-agent" are synonyms, as are "HITL" and
  "ready-for-human". The canonical word is the Matt Pocock role; the short
  form is a transitional alias.
- "HITL" was used for both the **human label** and live human oversight of a
  running session. Resolved: HITL is only the label; oversight is a
  **supervised session**.
- "Fleet" was used for both concurrent runs and the set of enrolled daemons.
  Resolved: **fleet** means the enrolled daemons; runs are told apart by their
  run id, never by fleet membership.
- "Session" names three things: the vendor's session (one CLI conversation in
  its **session store**), the daemon-hosted **ADE session**, and the
  **supervised session**. It never means one issue's execution inside a
  **run**.
- "GitHub" and "forge": **forge** is the neutral word, for contracts that must
  not depend on one vendor; GitHub is today's only forge, and prose that names
  it where it means that forge is correct. A repo with no remote has no forge,
  so the queue, labels and forge queries do not apply to it.
- "Worktree" and "checkout": "worktree" is the operator's word; a
  **checkout** is a worktree that Ralphy created. "Checkout" never means
  switching a branch; that is a **branch switch**.
- "Ignored" was used for four things. Resolved: an **ignored path** is git's
  answer from the repo's ignore rules; a **run artifact** is kept out of the
  change set by Ralphy's own rule; the folders the file tree never lists are
  neither; and the ADE search always includes `.ralphy/`. Which files
  are ignored is a fact of the local working tree, never of the forge.
