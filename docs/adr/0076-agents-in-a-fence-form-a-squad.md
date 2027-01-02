# Agents in a fence form a squad and talk only through the squad chat the daemon keeps

Status: proposed
Kind: structural
Protects: integrity of change, consistency of the ADE, security

Amended by ADR-0114 (proposed: D19, Grok Build replaces Cursor, and what was
measured for Cursor must be measured again).

Amended by ADR-0112 (proposed: tasks with dependencies and attempts are kept in a store of work items, outside the daemon).

Amended by ADR-0079 (proposed: the console output an agent reads comes from the daemon's screen of the session).

Amended by ADR-0085 (accepted: D9 has one kind of state source, a file; the attention list of D13 is decided there, and a squad is one of its sources).

## Context

An operator already builds teams of agents by hand. On the **stage**, the
operator puts agent consoles (Claude, Codex, OpenCode…) inside a **fence**
named for a job, such as "backend" or "planning", and wants the agents in
it to work together while the operator watches. Today Ralphy has no path
for that:

- The only way into a console is the **writer slot**: a person typing in a
  browser (ADR-0051). The daemon itself never puts input into a session.
- A **run** cannot be reached at all while it runs: the daemon gives it a
  null stdin (`crates/ralphy-daemon/src/dispatch/spawn.rs`), and the only
  control is the cooperative stop (ADR-0054).
- Agent state (`working`, `waiting`, `done`) exists only for Claude, from
  its hooks (ADR-0059). The other vendors show nothing.
- The fence has a meaning, not a behaviour. Which console is in which fence
  is the rule of ADR-0051 §6 (the middle of the window's title bar). The
  browser owns it (`fenceOf` in `crates/ralphy-daemon/assets/ui/wb-geometry.ts`);
  the daemon has a second copy for the desk history only
  (`crates/ralphy-daemon/src/desk/membership.rs`), held to the first by the
  fixture `ui-tests/fixtures/api-desk--fence-membership-cases.json`.
- When an agent needs the operator, each source reaches the operator a
  different way, or not at all (the dot on a console, a Telegram push for a
  run, a forge label).

Measured on 2026-10-11, on Windows, with Claude Code 2.1.296, codex-cli
0.160.0 and opencode 1.18.32 (records in
`docs/research/agent-squads-foundations-2026-10-11.md` §14):

- All three accept an MCP server over HTTP with an `Authorization: Bearer`
  header given at launch: Claude by `--mcp-config`, Codex by
  `-c mcp_servers.<n>.url` and `bearer_token_env_var`, OpenCode by
  `OPENCODE_CONFIG_CONTENT`.
- A charter can be given at launch: Claude `--append-system-prompt`, Codex
  `-c developer_instructions`, OpenCode `instructions`.
- State: Claude and Codex have hooks (Codex accepts them per launch with
  `-c` and `--dangerously-bypass-hook-trust`; its Stop hook must print
  nothing). OpenCode's TUI is a client of a local server that streams
  `session.status` (busy, idle) and `session.idle`.
- A way in without typing: Claude hooks (`additionalContext`,
  `asyncRewake`, a Stop `block`), OpenCode `POST /session/:id/prompt_async`.
  `codex queue` stores a message for a session but does not wake it unless
  the TUI runs on Codex's shared app-server daemon.
- Claude has its own messaging between sessions of the same OS user
  (`SendMessage`), with no per-sender scope. Codex and OpenCode have none.
- The OpenCode server outlived the shell that started it.

Read on 2026-12-04 (documentation and open-source bridges, not run):

- Claude's messaging between sessions has two directions. Denying
  `SendMessage` stops only sending; `crossSessionInbound: "refuse"` in the
  settings stops receiving.
- Every bridge studied puts the message text into the receiver as a user
  turn. One desktop tool keeps the text in a store and types only a fixed
  pointer line into the terminal, and only when the agent is settled and the
  operator has no draft. That works for a CLI with no hook.
- `codex queue --remote <socket> --thread <id>` wakes a Codex session on
  Linux (Codex 0.165, reported by a bridge).
- A lost "turn ended" event can hold every later wake-up forever unless a
  per-turn timer clears it.

Each vendor CLI owns its agent loop. Ralphy cannot change how a loop takes
input; it can only use the doors each vendor documents.

## Decision

**D1. Two operating modes.** In *unattended* mode a **run** works the queue
and its **phase roles** talk only through **role artifacts**. In
*supervised* mode the operator runs agent consoles on the stage. A squad
exists only in supervised mode. A run never joins a squad and never gets
the squad tools. A run that a member starts from its own shell is a run like
any other: `ralphy run` removes `RALPHY_SQUAD_TOKEN` and `RALPHY_SQUAD_URL`
from its environment when it starts, before it launches an agent (D6).

**D2. A fence is a squad, and the daemon owns who is in it.** A console
belongs to the fence that holds the middle of its title bar, by the rule of
ADR-0051 §6: half-open, the first fence that holds the point wins, and a
missing rect is read at the origin; fences never overlap, so the answer is
unique. A console outside every fence is in no squad.

- **The squad fact comes only from the daemon.** The daemon computes
  membership from the stored **desk layout**, with the copy that already
  exists in `desk/membership.rs`, which becomes the owner of the squad fact. Everything that acts on a
  squad (the scope of a squad message, of a console token, of `agents_list`)
  reads it there, and nowhere else.
- **The browser keeps the same rule for its gestures.** While the operator
  drags, resizes, locks, tiles or detaches, the browser applies the rule to
  the rects on its own screen, which the daemon has not stored yet. It never
  uses its own answer to show or decide squad membership; the squad shown
  on the stage is the daemon's.
- **The two copies are one rule, held by one fixture.** The fixture that
  already exists is read by the Rust test and by the browser test. A change
  to either copy that the other does not follow fails the build.

**D3. The squad chat is the one channel between agents in a squad, for
every vendor.** Each fence has one **squad chat**. A **squad message** is
written by one agent console, or by the operator from the ADE, through the
daemon, which sets its author; only a message from the ADE's session is
marked as the operator's. The daemon writes a squad message of its own only
where this ADR says so (D10, D11), and marks it as the daemon's. A reply to a squad message joins its thread. A
**mention** names a member; only a mention sends that member a **squad
alert** (D5), and a squad message with no mention alerts nobody. A mention is a name
in the `to` list of `chat_post` or the name of a **squad member** written as
`@name` in the text (D24). A reply also mentions the author of the message it
answers, so an answer always reaches the one that asked. Inside a fence, a
vendor's own messaging between sessions is turned off in both directions
where the vendor allows it (Claude: a permission deny rule on `SendMessage`
and `crossSessionInbound: "refuse"` in the per-console settings), and so are
a vendor's own sub-agents where they take a member's name as their own
(measured 2026-12-06: Copilot tried its own agent `backend-` first). Outside
every fence, nothing about the vendor changes.

**D4. A squad message reaches an agent only as a tool result.** An agent
reads the squad chat with an MCP tool. Each squad message is wrapped with
its author and the author's duty (`backend-2 (lead)`), and marked as coming
from another agent or from the operator. Its content never
enters a session as a user turn, a system reminder, a hook reply, or bytes
typed into a PTY.

**D5. A squad alert carries no content.** A **squad alert** is a fixed text that
Ralphy writes, saying that a squad message mentions the agent and which
tool reads it. **A message starts a turn for each member in
its `to`. A plain mention never does:** a name that is only in the text, as `@name`
(D24). A plain mention alerts a `working` member when its turn ends, and an idle member
not at all: the member reads it with its next squad alert or its next turn. Only these
start a turn for an idle member:

1. any message that has the member in `to`, also one that only informs. The operator
   decided this on 2027-01-02: a decision of the lead, sent as *inform* to an idle
   member, had stopped a test squad;
2. the answer that closes a **squad request** the member opened. When the
   message asked several members, the alert comes with the last answer, or at
   once with a `failed` result. A later message of that member that answers the same
   request is a **correction**, and alerts the author too (D10);
3. any mention by the operator, because a person who writes waits for a reaction;
4. a new session of a member that has an open squad request on it, or an
   unread message of this list;
5. a *withdraw* of a squad request on it, so that it stops early;
6. an *urgent* message that mentions it, and a squad message the daemon
   writes (D10, D11).

So to name an agent in the text costs no turn.
It goes in by the vendor's documented way: a hook reply for Claude; for
OpenCode, the state plugin Ralphy gives at launch (ADR-0085), which calls
`session.prompt` on its own session with `delivery: "queue"` (measured
2026-12-05: an idle session starts a turn in about 2 s; a busy one takes it
when its turn ends). This works only when the console runs `opencode
--standalone`: without it the TUI joins the user's shared OpenCode service,
which does not read the console's `OPENCODE_CONFIG_CONTENT`. Every OpenCode
console Ralphy launches uses `--standalone`; the TUI then runs its own
server on stdio, with no TCP port, which ends with it. For Copilot and `agy`
a stop hook gives the squad alert when a turn ends; an idle session gets the
typed squad alert (D19). For Codex it is `codex queue --thread <id>`, which
starts a turn in an idle console with no app server (measured 2027-01-02, 0.179.0).
The thread id is known only after the first turn of a session, so the first alert of
each session is typed. The id of an ended session is never used: the command says
that it queued the message, and nobody gets it. Grok Build accepts an `asyncRewake`
hook and does not wake by it, so it gets the typed line (measured, 2.0.31). Ralphy
starts no vendor server for a squad alert.

- **An alert is delivered when a turn starts, not when it is sent.** A hook that
  ended or a command that said "queued" is no proof. When no turn starts in a
  short time, the alert is not delivered: the squad panel names the member and says
  that it did not start, because its console may show a question, such as the trust in
  a folder. The typed line is not sent again while that is not known.

- **"Can it take an alert" is not "is it working".** A squad alert never
  interrupts work by default: for a receiver in a turn it waits until the turn
  ends. A member whose turn ended and that only has a task in the background,
  such as a development server, is shown as `working` (ADR-0085 E3), and can
  take an alert. A member that is `waiting` has a question of its vendor open:
  the alert is kept until the operator answers it. The
  author may mark a squad
  message *urgent*; an urgent squad alert goes in between two tool calls, only
  where the vendor has that door (Claude `PostToolUse`). Elsewhere an urgent
  message alerts like any other. Urgent messages count in the fence budget
  (D15).
- **A typed squad alert is the floor.** A vendor with no hook and no server
  gets the squad alert typed into its PTY: the fixed text, then Enter as a
  second write. It is typed only when all hold: the agent is `done` by an
  event of its vendor that says the turn ended, the input line holds no
  operator draft, and the operator has not typed in that console for a few
  seconds. Otherwise the daemon keeps it and tries again later. **It is never
  typed while the member is `waiting` or `unknown`:** the Enter could accept a
  permission question that is open on the screen. A vendor with no such event
  gets no typed alert, and the squad panel says so. Claude, OpenCode and Codex
  keep their documented doors.
- **A lost turn end does not block.** There is no timer of its own here: a
  `working` state that gets too old becomes `unknown` (ADR-0059 §6), and the
  pending alert may then go in by a documented door, never by typing.
- **One squad alert covers everything unread.** There is no second one while one
  is pending. It stops being pending when the member calls `chat_read`,
  when its turn ends, or when its state becomes `unknown`.
- **A mention gets at most two squad alerts:** the first and one more try. Then the
  daemon stops. A squad request that the message opened is overdue at once, with the
  reason "did not read the message" (D10); a plain mention stays `unread`,
  which the squad panel shows and nothing else acts on. A new session of the member starts
  the count again. The alert after a usage limit (D10) does not count.

**D6. Agents reach the daemon through one squad route, by MCP or by the
CLI, with a console token.** The daemon serves MCP over HTTP, and
`ralphy squad` offers the same tools as commands (`list`, `send`, `read`,
`status`, `ask`). Both call the same route and carry the same token.

- **One owner.** The squad is a module of the daemon (`squad/`, like
  `attention/` and `agent_state/`), not a new crate. One Rust enum in it
  lists the tools of D7; the MCP tool list and the `ralphy squad`
  subcommands are both built from it. The CLI only carries a request to
  the route and prints the answer; it holds no squad rule.
- **The MCP host is one daemon module, `mcp/`, on `rmcp`**, the official
  Rust SDK of the protocol (3.x, pinned to a minor version), on its HTTP
  transport for `axum`, stateless, with JSON answers. It is Ralphy's one
  MCP surface: the squad is its first user, and later users (D14, others)
  add their tools to it. It enters under a dated exception of ADR-0072 D12.
  - `mcp/` is the only module that imports `rmcp`. It owns the route, the
    body cap (ADR-0072 D11), the bearer check as an `axum` layer before
    `rmcp`, and the dispatch of `tools/list` and `tools/call`.
  - Host and Origin are checked by the daemon's existing guard; `rmcp`'s
    allowed hosts are set from it, so the rule has one owner.
  - The groups of tools are a closed enum (`Squad`, later
    `ConsoleOperation`…), matched exhaustively. Each domain module owns its
    tool enum, inputs and handlers in plain Rust, with no `rmcp` type.
  - A token resolves to a caller and a scope. The host shows in
    `tools/list` and dispatches in `tools/call` only the tools of that
    scope; a console token never opens a group it was not given for.
  - A contract test with no network replays the requests the five v1
    clients really send (measured 2026-12-05: Copilot sends `server/discover`
    before `initialize`; the 2026-07-28 protocol has no `initialize`), plus
    a missing token, a body over the cap and a foreign Host.
- **The charter** teaches the MCP tools and names the CLI as the fallback.
  The CLI needs an allow rule per vendor, so a squad call does not stop the
  agent for a shell approval (measured 2026-12-05): Claude
  `Bash(ralphy squad:*)` and `PowerShell(ralphy squad *)`; OpenCode
  `"ralphy squad *": "allow"` (needs `--standalone`); Copilot
  `--allow-tool='shell(ralphy:*)'`, which also lets it run every other
  `ralphy` command, so a narrower rule must be found before Copilot joins; `agy` `command(ralphy squad)`. Codex
  runs it inside its sandbox without asking, and reaches the loopback.
- **The console token.** Each agent console in a fence gets one when its
  session starts. It names the console by its stable desk record id, not by
  the session id. It opens only the squad tools of D7, for that console's
  fence. It dies with the session. Moving the console out of the fence
  takes the scope away at once.
- **Where the token lives.** The daemon puts two variables in the console's
  environment: `RALPHY_SQUAD_TOKEN` and `RALPHY_SQUAD_URL` (the squad route
  on the console's own daemon). Both MCP and the CLI read them; the CLI
  never finds the daemon through the pidfile for a squad call, because a
  vendor sandbox may see another home folder. A vendor that cannot read a
  header value from the environment (`agy`, measured 2026-12-05) gets the
  token written into its MCP config, in an owner-only folder the daemon
  makes for that console and deletes when the session ends. Every child
  process of the agent inherits the token; this is accepted, because the token reaches
  only the squad of that console. A **run** the daemon starts never gets
  either variable. A run that a member starts from its shell inherits them
  and removes them when it starts (D1).
- **Where the token is checked.** The squad routes check it on every bind,
  loopback included, with their own check, outside the daemon's access
  policy: they decide who the sender is, not only who may connect. A
  console token is accepted on no other route, and no other credential
  (the daemon's access token, a browser session) is accepted on the squad
  routes.

**D7. The squad tools are a closed set:** `whoami` (the caller's own place
in the squad: its name, avatar, duty and charter, fence, lead and squad
rule, its repo and tree, the squad requests it opened and the squad requests on it, each
with its kind and whether it is overdue, and the squad plan of
D20), `agents_list` (the members of the
caller's fence that its **squad rule** lets it see, with **duty**, vendor,
state, **status note**, and the repo and tree each one works in),
`chat_post` (text, one intent, `to`, an optional `reply_to` and an optional
*urgent*, by D24),
`chat_read`, `attachment_read`, `status_set`, `name_set` (D25), `ask_human`. The `ralphy
squad` CLI has one subcommand for each (D6). No tool blocks
while it waits for a message: an agent is never held in a tool call by the
squad. A new tool is a decision. The console operation tool of D14 is
separate and has its own rule.

- **`chat_read` with no argument returns only the unread squad messages
  that mention the caller or answer it, each with its id and its thread,** and marks them
  `delivered` (D24). It also says which of them the caller owes an answer. It
  is what a squad alert asks for. Asked for a thread, or for the chat from a
  cursor, it returns that, paged and capped. An agent never pays for the
  whole chat unless it asks. With nothing unread it says so and tells the
  agent to end its turn, because a squad alert will come (measured 2026-12-06:
  Codex called an empty `chat_read` 3 to 5 times in one turn, and Cursor
  went round `whoami`, `chat_read` and `agents_list` for 280 s).
- **`whoami` is how a session finds its role again.** The charter tells the
  agent to call it first in a new session and whenever it is unsure of its
  role. A session is then disposable: after a relaunch, a reset or a
  compaction, the role and the open work come back from the daemon, not
  from the vendor's session (measured 2026-12-06 on Claude, OpenCode,
  Codex, `agy`, Copilot and Cursor: a fresh lead session called `whoami`
  first and named its open squad request and the squad plan).
- **What a member may read follows the squad rule (D21).** Under *open*,
  any member may read the whole chat. Under *through the lead*, a member
  reads only the threads it wrote in or was mentioned in; the lead reads
  all. The operator reads all in the ADE.
- **`ask_human` is a squad message that mentions the operator.** It opens
  the attention request of D13; the operator answers in its thread from the
  ADE, and the answer closes the squad request (D10).
- **Where a member works is a fact of the daemon.** A fence is not bound to
  one repo, so `agents_list` and `whoami` name each member's repo and its
  tree: the primary tree or a **Checkout** (ADR-0063), with the branch that
  tree is on. The daemon of the member's console reads them from the desk
  record and from git, and adds the same facts to each *result* (D10). An
  agent never writes them: an agent's claim is not evidence (ADR-0072 D8).

**D8. A member is joined only when the daemon sees the wiring work.** A
member is *launching* until the daemon receives its first MCP call or its
first state event; then it is *joined*. If that does not happen, it is
*degraded* and shows why (an untrusted hook, a refused MCP server, a server
that did not start). A moved-out console is *left*; a closed one is
*ended*. A console whose session ended and may come back (ADR-0083) is
*inactive*: it keeps its name, its mentions and its squad requests, and gets one
squad alert when it returns (D5). A console with an open squad request on it is
not deactivated for being idle. At join the daemon records the vendor's session id, which is the
address for that vendor's squad alert and the key for a later resume.

**D9. Agent state has one fold and one kind of source: a file the vendor
fills** (ADR-0085 D2), through a hook command (Claude, Codex) or a plugin
Ralphy gives at launch (OpenCode). Its lines become vendor-neutral raw
events, folded by one rule into `working`, `waiting`, `done` or `unknown`
(ADR-0059). A vendor with no source is `unknown`.

**D10. A squad request closes by what was asked, its deadline follows the member's
state, and a stuck squad is named.** A squad message marked *expects a
reply* or *expects a result* opens one squad request for each member in its `to`
list (D24); any other mention opens none. *Expects a reply* is for a question;
*expects a result* is for work.

- **What closes a squad request.** A squad request for a reply closes when that member
  replies to the message that opened it. A squad request for a result closes only when
  that member answers that message with a *result*: `finished` or
  `failed`. Which message an answer belongs to is in D24. Any other reply of that member leaves the squad request open, so "I am
  starting" or a question back does not end the work. `failed` means the
  member could not finish. Finished work with bad findings is `finished`,
  and the text lists the findings. A reply in another thread closes
  nothing. A `failed` result alerts the author at once.
- **The author may withdraw a squad request.** The author answers its own message
  with a *withdraw* that names the member in `to`; with an empty `to`, it
  withdraws every open squad request of that message. Each of those squad requests
  closes as *withdrawn*. The operator may withdraw any squad request from the ADE,
  because the author may have left the squad. A reply or a result that the member posts after
  that is kept in the thread, and the tool result tells the member that the
  squad request was withdrawn. It is not refused: it may be the only news that work
  exists on a branch.
- **A result can be corrected.** A member that changes finished work after its
  *result* posts again with `reply_to` set to the message that asked. The squad request stays
  closed, the author is alerted, and the panel shows the correction under the
  result. Measured 2027-01-02: in 5 of 6 runs a member finished, then followed a
  message of the operator and changed its work, and the lead was not woken.
- **A withdraw undoes nothing.** A member that already did the work does not remove
  it by itself: it says what it did, and the author decides. Measured 2027-01-02: the
  withdraw came after the work in 5 of 6 runs, and 3 of those members deleted
  their file without being asked.
- **When a squad request is overdue.** The daemon has one deadline setting, 10
  minutes by default. A squad request is *overdue* when it is open and its member
  has not been `working` for one deadline. While the member is `working`
  the squad request is not overdue, however long the work takes. A `working` state
  that gets too old becomes `unknown` (ADR-0059 §6); for a member whose
  state is `unknown`, the deadline counts from the time the squad request opened. A
  squad request is overdue at once when its member is *ended*, *left* or *degraded*
  (D8), has stopped on a usage limit (ADR-0085), or did not read the message
  after two squad alerts (D5).
- **A squad request for a result pauses while its member waits for someone else.**
  Its deadline does not count while that member has an open squad request of its own
  that is not overdue, an `ask_human` included. When the pause ends, the
  deadline starts again from zero, so the member has time to act. A squad request for
  a reply never pauses, so the late one is named: when `backend` asks the
  lead a question about its task, the squad request on the lead becomes overdue, not
  the one on `backend`. Squad requests for a result that form a circle do not pause,
  or none of them would ever be overdue. A pause is computed, never stored,
  and it does not hold back a squad request that is overdue at once. A squad request on the
  operator is never overdue: it is already an attention request (D13).
- **An overdue squad request is told to its author once, with the reason.** The
  daemon posts one squad message of its own in the squad request's thread. It
  mentions the author and gives the reason: no answer, the message was not
  read, the member ended, left, is degraded, or hit a usage limit, with the reset time when the
  vendor gives one.
- **After a usage limit.** When the reset time of a member's limit passes
  and that member still has an open squad request on it, the daemon alerts that
  member. With no reset time the daemon sends nothing; the
  author already knows.
- **The state of a fence is the first of these that holds:** *needs
  operator* (a member waits for the operator); *active* (a member is
  `working`); *stalled* (a squad request is overdue; an unread mention
  that only informs never makes a squad stalled); *can't tell* (a member is `unknown` or *degraded*);
  *idle*. So a member that is *degraded* or `unknown` does not hide a
  stalled squad, and *can't tell* is never shown as *idle*.

**D11. A stalled squad goes to its lead first, then to the operator.** A
fence has at most one console with the duty *lead*; the daemon refuses a
second. A stalled squad gets a squad message from the daemon that mentions
the lead and names who waits for whom, and why each squad request is overdue (D10).
It starts a turn for an idle lead (D5): in a stalled squad nobody is
`working`, so the lead is idle. If the squad is still stalled after one
more deadline, or has no lead, the daemon opens an **attention request**.

- **The lead plans and delegates; it does not change the code.** Its
  charter says so, and a lead console is launched without the vendor's
  file-write tools where the vendor allows it (Claude
  `--disallowed-tools`), as a backstop. Measured 2026-12-06: told "fix it
  now", a lead on each of the six vendors delegated with `chat_post` and
  changed no file, by the charter alone.
- **Every author hears when its squad request is done,** the lead and any other
  member, by rule 2 of D5. So nobody polls.
- **The lead asks the operator for what it may not do.** The lead cannot
  start a console, end one, or start a **run**. Its charter tells it to ask
  with `ask_human` (D7): for a new member, naming the duty, the vendor and
  the tree it should work in; for a member to be ended; for a run on an
  issue. The operator does it in the ADE, and the operator's reply closes
  the squad request.

**D12. A duty belongs to the console.** It is stored on the desk record,
like the **console name** (ADR-0066). Its charter is a file under
`~/.ralphy/duties/` by default; a repo may also hold one, read only, when
its team wants duties under version control. Its description is what
`agents_list` shows. Only the operator gives or changes a duty: an agent
cannot make itself the lead. A duty grants no permission: the charter asks, the
existing guard enforces.

- **A duty starts from a template.** Ralphy ships five: lead, builder,
  reviewer, tester and researcher. The operator may add more under
  `~/.ralphy/duties/`; the files of a repo are offered as templates too.
- **A change belongs to one squad.** To edit a duty in a squad makes a copy
  that only this squad uses, kept by the daemon with the squad state. The
  template does not change, and the operator can go back to it.
- **The duty *lead* is reserved.** It cannot be deleted or renamed, and no
  other duty takes its name. Its base rules are fixed (D11: it plans and
  delegates, and changes no file); the operator adds instructions after them.
- **An edit applies to the next session of a member,** because the charter goes
  in at launch. Until then the squad panel says "relaunch to apply", and
  `whoami` returns the charter that the session started with.
- **The charter goes in by a door that a compaction does not drop:** a
  system prompt, an instructions folder or a session-start hook (D19),
  never a user turn. Measured 2026-12-06 on Claude: after `/compact`, a
  charter given as a user turn survived only as the summary's paraphrase
  ("my original role instructions were lost in the compaction"); a charter
  given by `--append-system-prompt-file` survived word for word.
- **Ralphy never writes into the checkout to wire a squad.** The charter,
  the MCP config and the hooks go in by launch flags, environment variables,
  or files in a folder Ralphy owns outside the checkout, which the daemon
  deletes when the session ends. `AGENTS.md`, `CLAUDE.md`, `.cursor/`,
  `.codex/`, `.opencode/` and `.github/` of the repo are the team's, not
  Ralphy's, and the vendor's global config under the user's home is not
  touched either. Measured 2026-12-06: the checkout stayed clean on all six
  vendors.
- **One member that writes per tree.** The charter of a duty that changes
  code tells the agent to change files only in the tree of its console. The
  lead's charter tells it to ask for one **Checkout** (ADR-0063) for each
  member that writes. The daemon does not enforce this, because a duty
  grants no permission; `agents_list` shows two members in one tree (D7),
  so the lead and the operator see it.

**D13. The attention list is derived in the daemon.** An attention request
lives while its source says so: a console agent `waiting`, a run agent
`waiting`, a stalled fence, an `ask_human`. Only an `ask_human` is stored,
until it is answered or its console closes. The answer to an `ask_human`
is the operator's reply in its thread (D7), read as a tool result (D4). A vendor's own prompt (a permission menu, a
question in its TUI) gets a "go to the console" action, not remote typing.

**D14. The console operation tool reaches only free consoles in the same
fence.** An agent may send text and named keys to a **free console** in its
fence and read its output. It may not do this to an agent console: that
would turn another agent's words into the operator's. The operator sees the
typing live and a mark on the console. The tool waits while the operator is
typing. The audit log records what the agent sent, apart from the operator's
input. The output the agent reads (`read_screen`) comes from the daemon's
screen of the session (ADR-0079), not from the raw ring: the raw ring holds
bytes written at several widths and cut at any byte.

**D15. A fence has a budget.** The daemon limits squad messages per fence
per hour and the length of a thread, and refuses `chat_post` past either
limit, with the reason. Messages of the operator and of the daemon do not
count. A message that closes a squad request (a reply, a *result* or a
*withdraw*) is never refused by these limits: the squad request would stay open
for ever.

**D16. The squad chat is an append-only JSONL log of events, one file per
fence, in the daemon store.** One writer, the daemon. No database in this
decision.

- **Each line is one event**: a squad message posted, a mention delivered,
  read or given back (D24), a squad alert sent, a squad request opened with its kind, a squad request overdue with the reason, a squad request closed
  with how it closed (a reply, a result and its mark, or withdrawn). "Read"
  is a line, never an edit of an older line. The one rewrite of an older
  line, apart from compaction, is the erase of D24.
- **The format can grow.** Each line has a version, and a daemon that rewrites
  the file keeps the fields it does not know. A "delivered" line holds the id of
  the session it was delivered to. A squad request is known by its message and
  its member.
- **At boot** the daemon folds the file into the open state: unread
  mentions, open squad requests and the attention requests that come from them.
- **Compaction, not blind rotation.** When a file passes its size cap, the
  daemon rewrites it with the open state and the recent history the chat
  shows (7 days to start). An open thread (D24) is never dropped.
- **Every input has a cap** (ADR-0072 D11). A squad message's text is at
  most 16 KiB. Longer content goes in one **attachment** of the message, up
  to 1 MiB, which the daemon keeps beside the fence's log and drops with its
  thread. An agent reads it with `attachment_read`, under the rules of D4
  and the visibility of D7. A message may also name a file of the repo, but
  only a member with the same repo id and checkout can reach it (#1172).

**D17. Removed (2026-12-05).** It ended the process tree of an OpenCode
server behind a console. No such server is started: state comes from a
plugin (ADR-0085 D2), and so does the squad alert (D5).

**D18. The fence scope holds for Ralphy's channel only.** Each vendor keeps
doors of its own that any process of the same OS user can use (Claude's
messaging between sessions outside a fence, `codex queue`, an OpenCode
server that the user starts). The ADE and the docs say so.
The squad is a way to work together, not a sandbox. The same is true of the
operator's name: with the default policy on loopback, any process of the same
OS user can call the routes of the ADE (ADR-0072), so an agent that tries can
post as the operator. The squad routes never mark a message as the operator's;
only `require-login` or `require-token` closes the other way.

**D19. The v1 vendors are Claude, OpenCode, Codex, Copilot and Antigravity
(`agy`), joined in that order, then Cursor once its S3 and S4 are
measured.** A vendor joins a squad by a checklist in
the ADR-0040 inventory: S1 MCP at launch, S2 charter at launch, S3 a state
source, S4 a squad alert. S1 is met by MCP or by the CLI (D6), and S4 by the
typed squad alert when the vendor has no other door (D5). A vendor with no
state source is `can't tell`, shown as such.

- **Copilot** (1.0.117, measured 2026-12-05): S1 by
  `--additional-mcp-config` with a header filled from
  `RALPHY_SQUAD_TOKEN`, plus `--allow-tool`; S2 by
  `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`; S3 follows ADR-0085 (a plugin folder);
  S4 by the `agentStop` hook answering `block` at the end of a turn (the
  folder must be trusted), and the typed squad alert when idle.
- **`agy`** (1.5.20, measured 2026-12-05): S1 by a plugin in an
  `--add-dir` folder, with the token written in the file (D6); S2 by the
  plugin's `rules/AGENTS.md`; S3 by ADR-0086 D9, which knows `working` and
  `done` but never `waiting`; S4 by the `Stop` hook answering `continue` at
  the end of a turn, and the typed squad alert when idle. Its MCP tools inside
  an interactive console are not measured yet (the test root stopped at
  the vendor's terms screen). The plugin needs its `plugin.json`: without
  it neither the MCP config nor the rules load (measured 2026-12-06,
  1.5.25).
- **S2 for each vendor, measured 2026-12-06** in headless runs, with the
  checkout clean after each (D12): Claude 2.1.337
  `--append-system-prompt-file`; OpenCode 2.3.2 `OPENCODE_CONFIG_CONTENT`
  with `instructions` naming the charter file (`--standalone`); Codex
  0.173.0 `-c developer_instructions=…`, which adds to the base prompt
  (`model_instructions_file` would replace it); Copilot 1.0.121 and `agy`
  1.5.25 as above. Codex refuses MCP calls in `exec` unless the server has
  `default_tools_approval_mode="approve"`.
- **Cursor** (Cursor Agent 2026.08.31, measured 2026-12-06): S1 and S2 by a
  plugin folder given with `--plugin-dir`: `.cursor-plugin/plugin.json`
  names the MCP config, and `hooks/hooks.json` has a `SessionStart` hook
  (matcher `startup|clear|compact`) that prints `{"additional_context":
  <charter>}`, so the charter is given again after each compaction. A
  `rules` entry in the plugin, `.cursor/` in an `--add-dir` folder and
  `CURSOR_CONFIG_DIR` did not load. Run with `--force`, Cursor wrote the
  user's global `~/.cursor/mcp.json` on its own when the MCP was missing,
  so a failed S1 must stop the launch. S3 and S4 are not measured.
- A vendor that fails S1 or S2 does not join, and the ADE says why.

**D20. Presence is read, never pushed.** No squad message or squad alert goes out
when a member joins. A joining agent gets the members of its fence in its
charter at launch. Each member keeps a one-line **status note** with
`status_set`; the others read it through `agents_list`, and the operator
sees it on the console. An empty note shows the duty description. The note
is squad state that the daemon keeps, not a field of the desk record: the
browser stays the only writer of the desk layout. **The lead's note is the
squad plan:** up to 8 KiB, it says who does what and what was decided.
`whoami` returns it to every member and `agents_list` shows it, so the plan
outlives every session of the lead and is read from any daemon of the
fleet.

**D21. A squad has a squad rule: who may talk to whom.** The operator sets it per fence:

- *open* (the default): every member sees every member, reads the whole
  squad chat and may mention anyone;
- *through the lead*: a member sees only the lead, may mention only the
  lead, and reads only its own threads (D7); the lead sees, reads and
  mentions all. Such a fence with no lead accepts no squad messages, and
  the ADE says why.

Members that must not talk at all go in different fences. The daemon
applies the rule to `agents_list`, `chat_post`, `chat_read` and the
stalled-squad message of D11.

**D22. A console of a peer joins the squad through its own daemon, which
only relays.** The daemon whose desk holds the fence owns every squad fact:
membership, squad rule, budget, the squad chat, status notes.

- The agent talks only to its own daemon on its own loopback (D6). That
  daemon issues the console token, keeps which token belongs to which of
  its consoles, and sends the squad alert. It keeps no copy of any squad fact.
- The fence's daemon opens a WebSocket to each peer that has a console in
  one of its fences, and keeps it open while there is one. Messages go both
  ways on it; the peer never opens a connection.
- The peer relays each squad call of its agent on that socket and returns
  the answer of the fence's daemon. Squad alerts for a peer member come down
  the same socket.
- While the socket is down, a squad call on the peer is refused at once
  with the reason "the squad's daemon is not reachable", and the peer's
  members are `can't tell` on the fence's daemon.
- **Files do not cross between machines.** A member on a peer sees only what was
  pushed. So a work order for it names a branch, and the author commits and pushes the
  work first. A message that gives work to a member on another machine with no branch
  in it is refused, with the reason. A result of such a member names its branch too.
- Until this is built, a peer console inside a fence shows as "not in the
  squad yet", never as silent.

**D23. A console joins a squad only when it is launched inside the
fence.** The squad wiring (D3, D6, D12) is given at launch, and a running
process cannot take new arguments or a new environment.

- A console moved into a fence after launch is *not wired*. It shows "relaunch
  to join the squad", with a button that relaunches it. Until session resume
  is built, the relaunch starts a new vendor session; with it, the session
  continues.
- A console moved out of a fence loses its scope at once: its token is
  refused (D6). The settings given at launch, such as Claude's deny rules,
  stay until the next launch, and the console shows that.
- **A member is a console that was launched in the fence and is still in it.**
  So a drag never makes a second lead: the daemon refuses the duty at the
  relaunch, and the operator gives another.
- Access ends at once; the rest waits some seconds, because a window crosses a
  border while it is dragged. When the move lasts, the member is *left*, and the
  daemon withdraws the squad requests it opened, because nobody would read the
  answers.
- The daemon never relaunches a console by itself when it moves.

**D24. A squad message has one fixed shape and never changes; the states
live beside it.** The daemon sets every field that the author does not
choose.

| Field | Meaning |
| --- | --- |
| `id` | a number that grows inside the fence: the order and the cursor |
| `thread_id` | the id of the first message of the thread |
| `reply_to` | the message this one answers, or none |
| `author` | a member (its desk record id, and its name, avatar and duty at that time), the operator, or the daemon |
| `intent` | exactly one: `inform` (the default), `expects_reply`, `expects_result`, `result` with `finished` or `failed`, `withdraw` |
| `to` | the members the message is for: each one is woken, and must answer when the message asks |
| `mentioned` | the members only named in the text |
| `urgent` | when the squad alert is sent (D5); it is not an intent |
| `text`, `attachment_id` | the content, under the caps of D16 |
| `created_at`, `erased_at` | when it was posted, and when its content was erased |

- **One intent for each message.** Work that is finished and then needs a
  review is two messages: the result in its thread, and the one that asks
  the reviewer in another. To reply is not an intent: any reply can close a squad request
  for a reply, and may ask a question back.
- **`to` says who the message is for; `@name` only names.** A member in `to` is
  woken (D5), and must answer when the message asks. A plain mention is a name that is
  only in the text. In a message that asks, with an empty `to`, every `@name` in the text
  goes into `to`: measured 2026-12-06, OpenCode and Cursor wrote the name in
  the text and left the list empty. A message that asks with neither is refused. The
  tool result says who now has a squad request and who was only named.
- **An answer names a message, not only a thread.** When `reply_to` is a
  message that asked the author of the answer, only that squad request closes. When it
  is another message of the thread and the answer fits exactly one open squad request
  there, that squad request closes. When it fits more than one, a plain reply is
  posted, closes none, and the tool result lists them; a *result* or a
  *withdraw* is refused with the same list, because a wrong guess would show
  work as finished or taken back.
- **A reply to a thread that moved is refused once.** When the thread holds
  messages of others that the caller did not get, `chat_post` posts nothing
  and returns them; the caller then posts again, changes the text or stops.
  The next try is posted even if the thread moved again, with the news in the
  tool result. The daemon knows what it delivered, so the agent reports
  nothing. A *result*, a *withdraw*, a message that starts a thread and a
  message of the operator are never refused by this rule.
- **A mention is `unread`, then `delivered`, then `read`.** `chat_read`
  delivers it; it is read when the turn it was delivered in ends. If the
  session ends first, the mention is `unread` again, and the next session
  gets it marked "delivered before, to a session that ended". With no signal
  for the end of a turn, the next squad tool call of the same session marks
  it read. There is no *handled* state: whether work was done is the squad request's
  fact.
- **A message may cite a work item, and a thread may create one** (ADR-0112
  D16). No squad tool is added for it, and no field is reserved now.
- **Each message that gives work starts its own thread.** A message that *expects a
  result* gets its own `thread_id`, also when it has a `reply_to`, which then only says
  where it came from. Questions about the work and its result stay in that thread. So
  the chat shows one line for each work order, with its state. In the tests of 2027-01-02
  all the work of a squad fell into two long threads.
- **A thread has no stored state and no close action.** It is *open* while it
  has an open squad request or a mention that is not `read`; else it is *quiet*. A
  squad request is taken back by *withdraw*, so there is one way to end it. A thread has no
  title.
- **A squad member has an identity and a name.** The identity is its desk record
  id: a rename or a relaunch keeps its squad requests and mentions, and a new console
  with the same name gets none of them. The name in the squad is not the
  **console name**, which may hold spaces and may repeat (ADR-0066): it has
  lower-case letters, digits and hyphens, and no other member has it. D25 says
  who chooses it. `operator` and `daemon` are reserved. An unknown name in `to`
  is refused with the list of the members the caller may see; in the text it
  stays text, and the tool result says so.
- **Nobody edits a squad message.** An author that made a mistake withdraws
  and asks again. Only the operator may *erase*, and only the content: the
  daemon removes the text and the attachment from the disk, and keeps the id,
  the author, the intent and the squad requests. An erase withdraws nothing. The ADE
  says that it does not undo what an agent already read, so a secret that was
  shown must be replaced.

**D25. An agent is named once, and its name lasts as long as its console.**
The **daemon identity** already has a name and an animal (ADR-0032); a squad
member gets the same two.

- **At join the daemon gives a name and an animal,** so nothing waits for a
  choice. The name comes from the console name: `fincal #1` gives `fincal-1`,
  with a number when it is taken.
- **The agent may choose once.** The first `whoami` invites it to, and
  `name_set` takes a name and an animal. The daemon refuses a name that is
  taken, reserved or badly formed, and an animal that is taken or not in
  Ralphy's list. A second call is refused, because a name that changes makes
  old mentions hard to follow. When the list has no free animal, one may repeat.
- **A name the operator gave wins.** When the console name does not have the
  default form `<prefix> #<n>` (ADR-0066 §2), the agent chooses only its
  animal. The operator may change both at any time.
- **Life of the name.** A relaunch, a clear and a compaction keep it. A console
  that moves to another fence and is relaunched there keeps it; if it is taken there, the daemon adds a
  number or gives another animal. When the console closes, the name is free.
  Old messages keep the name, the avatar and the duty of their time (D24).
- The name and the animal are squad state that the daemon keeps, not fields of
  the desk record: the browser stays the only writer of the desk layout.

**D26. The operator reads and writes the squad chat in the squad panel.** It
is one component, shown in two places:

- **beside the consoles,** opened by a button on the fence; a thread opens in
  the place of the chat, with a way back. It is built first. On a phone it fills
  the screen;
- **full size,** with the list of squads at the left, the chat in the middle
  and the open thread at the right.

What it shows:

- Each message has the avatar, the name, the duty as a label, and the time. A
  thread shows its number of replies.
- A message that asks shows the state of each squad request under it: who is
  working on it and since when, answered, finished, failed, overdue or withdrawn.
- A message that waits for the operator stands out and has a reply button. The
  count on the fence button is the number of these messages, not of every unread
  one. The attention list (D13) stays one list for all squads, and an
  `ask_human` in it opens the panel at its thread.
- **The console of a member shows the same avatar, name and duty label in its
  title bar.** The label and the window of the squad lead stand out from the
  others.

**D27. The first version is small, and the rest waits for what it teaches.**
D1 to D26 are the whole design. An independent review on 2027-01-02 found it
too large to build at once.

- **The first version:** the consoles of one fence on one machine, of any vendor that is
  enabled and that Ralphy knows how to wake, by one way in, the CLI, with
  `whoami`, `list`, `read` and `post`; the message shape of D24; causes 1 to 5 of D5;
  one door for the squad alert of each vendor: the `asyncRewake` hook for Claude,
  `codex queue` for Codex, the typed line for `agy` and Grok Build; a charter that says to run
  `ralphy squad` alone in its command line, because an allow rule does not match a
  line that joins it to other commands; a name and an animal given by the daemon; one lead, and
  a duty as a plain file; the squad panel beside the consoles, with the age of
  each open squad request.
- **Later, each with its own reason to start:** the second way in, the
  vendors with no measured door, peers (D22), the deadline with its pause, the *stalled* rule and
  the message of D11, *urgent*, attachments, compaction and erase,
  *through the lead* (D21), `name_set` (D25), the templates and the edit for one squad
  (D12), the refusal of a thread that moved (D24), `ask_human` as its own tool,
  the console operation tool (D14), and the full-size panel (D26).
- **The pause and the *stalled* rule are decided again with real use,** before
  the deadline is built. The review would replace both with one rule for each
  squad request: its author first, then the operator.
- **Before any code:** a spike that wakes an idle, interactive Claude, and that
  compares the ways in. Done on Windows on 2027-01-02
  (`docs/research/squad-wake-spike-2027-01-02.md`): the `asyncRewake` hook woke it in
  every case, and the CLI and MCP gave the same result in the dialogs.
- **When to stop:** the first version is compared with one Claude that uses its
  own sub-agents on the same task. If it is not better for the operator, the
  rest is not built.
  First comparison, 2027-01-02, three runs for each side: the same result, in less time, but
  the agents only delegated and did not talk. Second comparison, the same day, on a task where
  the agents needed each other's knowledge: they talked, the result was the same again, and
  the squad used more tokens, in part because the test answered its questions late. So the chat is not built because it gives better work
  than sub-agents.
- **The first version has one flow: a lead that gives out the work.** The operator chose
  this on 2027-01-02. Only the lead talks to the operator and to the members; each
  member has one duty, such as builder or reviewer, and answers the lead. A change goes out as
  a new message that *expects a result*. Free talk between members waits:
  the operator approved this on 2027-01-02.
  Third comparison, the same day, two runs for each side: Claude as the lead, Codex as the builder
  and `agy` as the reviewer gave the same result as one Claude with sub-agents, with half of
  the Claude tokens and 59% more time. So the reason to build it is to use several vendors
  and accounts in one flow that the operator can see, not better work.
- **A duty is not tied to a vendor.** The operator gives any duty, the lead too, to any
  member. What makes a console the lead is its duty, which `whoami` returns and the ADE
  shows as a label. No rule of the squad may name a vendor. Measured 2027-01-02: Claude and Codex
  as the lead, and Claude, Codex and Grok Build as the builder, gave the same result.

## Consequences

- **ADR-0066 is amended.** The title bar of a console in a squad shows the
  name of the squad member (D26); outside a squad it shows the console name.
- **The design system gets its entries first:** the squad panel, the duty label
  and the mark of the squad lead, in the change that builds them.
- **ADR-0051 is amended.** A fence gains a behaviour: its members form a
  squad, and its membership becomes a daemon fact (D2). The Rust copy in
  `desk/membership.rs` becomes the owner of the squad fact, and `fenceOf`
  in `wb-geometry.ts` stays for gestures, both held by the fixture that
  already exists. The comment of `membership.rs` ("the workbench owns this
  rule") and the row of ARCHITECTURE.md §7 change in the same change that
  ships D2.
- **ADR-0072 is amended.** A new trust zone: an agent in a squad. Its
  squad messages are untrusted data for the receiver, like an agent session's
  output. D7 of ADR-0072 gets one exception: a console token is given to the
  agent's process on purpose, scoped to D7 of this ADR, through
  `RALPHY_SQUAD_TOKEN` (D6), which every child of the agent inherits; the
  variable joins the list of secret variables the daemon knows. Codex hooks that
  Ralphy writes run with `--dangerously-bypass-hook-trust` for that one
  launch; no other hook gets the bypass.
- **ADR-0059 is extended** to two more vendors, by the file sources of
  ADR-0085. The shared `hook status` command prints nothing for Codex, whose
  Stop hook fails on `{}`.
- **ADR-0036 is extended**: the MCP route of `mcp/` and the `ralphy squad`
  CLI are a new kind of client, not a browser verb. They need rows in
  ARCHITECTURE.md §7 and §9, in the change that ships them, and so does the squad socket from the fence's daemon
  to a peer (D22). Before #1158 is built, check whether a socket the daemon
  already keeps open to a peer can carry it.
- **ADR-0040 gains a squad checklist** (D19). Squad wiring per vendor lives
  in the daemon's console spec, the Tier 4 place that already holds
  per-vendor launch arguments. The daemon still links no vendor crate
  (ADR-0032 §10).
- A relaunched console starts a new vendor session; the squad chat
  survives a daemon restart, the agents' memory does not. Resuming by the
  vendor's session id is later work.
- The delivery order is S0 (done), this ADR, then E1–E10 as listed in the
  research record §12a (G16), with the talk cut in slices: Claude only, with
  the *open* policy, first; then OpenCode and Codex; then Copilot and `agy`
  with the typed squad alert; then the urgent message and *through the lead*;
  then the operator's questions and the stalled squad. Peer consoles (D22)
  come after the local steps.
- The spikes of 2026-12-05 are recorded in
  `docs/research/squads-spikes-2026-12-05/` (the MCP SDK, permissions and
  the Codex sandbox, the OpenCode squad alert, Copilot and `agy`).
- Checks still open, each before its slice: the typed squad alert's settled
  test (it needs the code); `agy`'s MCP tools in an interactive console;
  the Codex squad alert door; whether `rmcp` hands the resolved caller to a
  handler; whether each v1 vendor marks its last reply as a *result* when
  the charter asks (measured 2026-12-06: OpenCode and Cursor left the
  optional `mentions` list empty). If a vendor leaves the mark out, the
  mark gets a second form before D10 is built, such as a fixed first line
  of the text, like the verdict of ADR-0077 D7.
- The spike of 2026-12-06 (the charter for each vendor, and `whoami`) is in
  `docs/research/squad-charter-and-whoami-spike-2026-12-06.md`. It used one
  charter, of a lead. **The texts of the five templates need their own spike
  before they ship** (D12).
- **Spikes the 2026-12-25 rules need, none run yet.** The squad alert must
  start a turn in an idle session for each vendor, because the stall
  message, the overdue notice and the alert after a usage limit depend on it
  (D5, D10, D11). A relaunch that adds the squad wiring must keep the
  vendor's conversation where the vendor can continue one (D23); continue
  was measured only with unchanged launch arguments. An agent that starts
  in a new **Checkout** may stop on a vendor's trust question or on a
  missing ignored file (D12). A usage limit in a console must reach the
  daemon for Claude and `agy`: the code maps both events, and neither was
  seen in a live console (D10).
- **The daemon gains an event that names a console.** D10 must know which
  console ended, left, degraded or stopped on a usage limit. Read on
  2026-12-25: the session manager gives a signal that names no console
  (`subscribe_changes` in `crates/ralphy-daemon/src/session/manager.rs`)
  and a count of turn ends for each console. The event is added with the
  slice that builds squad requests.
- **Not every vendor gives every signal of D10** (read in the state fold on
  2026-12-25, not measured live): `agy` sends no event for a permission
  wait; Cursor has no state source; a reset time is known only when the
  vendor's text names one. Where a signal is missing, D10 falls back to the
  deadline, and the squad checklist of ADR-0040 says which vendor lacks
  which.
- **`ralphy run` removes the squad variables** (D1). Every child of a
  member inherits them (D6), so without this a run started from a member's
  shell would carry them.
- OpenCode consoles move to `--standalone` in their own change, outside the
  squad: without it the state plugin of ADR-0085 does not load in an
  OpenCode 2.x console either.

## Considered options

- **Use each vendor's own messaging, and govern it.** Only Claude has one,
  and it reaches every session of the same OS user. Two channels would split
  the fence timeline and hide half of the squad requests from the stall rule.
- **Build an agent loop in Ralphy, so Ralphy can put input anywhere in it.**
  That is what an agent framework does when it owns the loop. It would
  replace the vendor CLIs, their subscriptions and their tools, which are
  what Ralphy drives.
- **A lead agent that routes every message (a tree).** It makes squad requests
  between peers impossible by shape, but takes from the operator the free
  team they asked for. A lead is a duty the operator may choose (D11), not a
  rule.
- **Type squad messages into the receiver's PTY.** Works for every TUI, but the
  receiver reads another agent's words as the operator's, and it collides
  with the operator's own typing.
- **Agent Client Protocol or a vendor's app server as the console.** Gives
  mid-turn control, but replaces the vendor's TUI that the operator watches
  and types into. It can come later, vendor by vendor.
- **Only the daemon computes membership, and the browser always reads it.**
  Most uses in the browser happen during a gesture, on rects the daemon has
  not stored yet; a round trip there would lag the drag or answer with the
  old layout. One rule in two copies, held by one fixture, keeps a single
  meaning without that cost.
- **A stored `fenceId` on each desk record.** A second fact that can
  disagree with the geometry: a console drawn outside a fence could still
  carry an old id.
- **A database (SQLite, libSQL) for the squad chat.** The volume is small, there is
  one writer, and every other daemon store is a file. SQLite through
  `rusqlite` is already in the daemon binary (read-only today, through the
  usage scan), so it stays the upgrade when a real query need appears.
  libSQL's extra value is replicas and sync between server instances, which
  the daemon is not.
- **Put the message text into the receiver as a user turn** (a push channel,
  an app-server turn, a write to the vendor's own inbox), as every bridge
  studied does. It breaks D4: the receiver reads another agent's words as
  the operator's.
- **A tool that blocks until a message comes** (the agent "listens"). Works
  for every MCP vendor, but holds the agent's turn open, spends tokens on
  each empty return, and depends on each vendor's tool timeout.
- **Announce a join by a squad message to every member.** Each join alerts or fills
  every inbox in the fence for news nobody asked for (D20).
- **A hidden fence, where an agent writes only to a name it was given.** A
  name read from a console title is a weak secret; a fence or *through the
  lead* gives the same isolation, enforced by the daemon (D21).
- **An MCP server written in Ralphy.** No new dependency and a small input,
  but each protocol version (two handshakes already in use) and each later
  feature of the protocol (progress, notifications, long calls) is Ralphy's
  work. Rejected because the MCP host will serve more than the squad. To
  reopen if, a year after it ships, it still serves only stateless tool
  calls, or if `rmcp` ships a major that changes code outside `mcp/`.
- **Wire every agent console at launch, in a fence or not.** The token and
  the tools would be ready for a later move, but every console would carry
  the squad tools, and Claude's deny rules still need a launch (D23).
- **Relaunch a console as soon as it moves into a fence.** No click, but a
  drag by mistake ends the agent's turn (D23).
- **The peer keeps a copy of membership, policy and budget**, pushed by the
  fence's daemon, and refuses from it. Two copies of three facts, and the
  copy can be old (D22).
- **The peer queues every squad message and the fence's daemon refuses
  later** by a message back. No copy, but a refusal is no longer immediate (D22).
- **A peer agent calls the fence's daemon directly.** It needs a connection
  from the peer back to the host, which the peer tunnel does not open and
  WSL's default network does not give (D22).
- **Private letters from one agent to another** (this ADR before
  2026-12-05). Each letter was seen only by its two ends, so the operator
  and the other members had no shared view, and a question and its answer
  were not tied together. The squad chat keeps the same cost, because only
  a mention alerts (D3) and `chat_read` returns only the caller's mentions
  (D7).
- **Every squad message alerts every member.** Simple, but the cost grows
  with the members times the messages, and it pushes news nobody asked for
  (D20).
- **A folder per lead with its role, its members and its notes**, kept by
  Ralphy. Membership comes from the stage and changes with each drag, so a
  copy in a file is out of date at once; a lead on a peer cannot reach a
  folder on the host; a vendor sandbox may refuse writes outside the repo.
  `whoami`, `agents_list` and the lead's note (D20) give the same facts,
  read live from their one owner.
- **A mention never wakes anyone; only an assignment does.** It stops
  cascades of runs, but needs tasks with owners, which this ADR does not
  have. D5 gets the same saving: a name in the text starts no turn.
- **A shared task board instead of a chat** (create, claim, finish, block).
  It coordinates work, not talk, and needs more states than a squad request. It can
  come later on top of the chat.
- **Squad tools for runs too.** A run's roles already have role artifacts,
  and the Copilot and Cursor adapters turn extra MCP servers off on purpose
  (ADR-0041, ADR-0042).
- **A squad request that any reply closes** (this ADR before 2026-12-25). "I am
  starting" closed the squad request, so the lead heard that its requests were done
  before the work began (D11).
- **One fixed deadline for every squad request.** A change that takes 40 minutes
  alerted its author after 10, while the member was still `working`.
- **A task kept by the daemon, with dependencies, attempts and a count of
  failed attempts.** One desktop tool studied does this; its engine is
  about 98,000 lines (read 2026-12-25). It would be a second state machine
  beside the run's. The *result* mark and the withdraw give the part a
  squad needs: work is finished only when its member says so, and the
  author can take it back.
- **Refuse a result that comes after a withdraw.** The refusal would throw
  away the news that the work exists (D10).
- **The agent names the branch of its result.** An agent's claim is not
  evidence (ADR-0072 D8); the daemon reads the tree and the branch (D7).
- **The lead starts a console by itself.** After the daemon starts, nothing
  starts without a click, except an Always on console (ADR-0083 D13). Read
  on 2026-12-25: the browser alone computes a rect inside a fence, and a
  console takes no model, effort or first prompt at launch. The lead asks
  the operator (D11).
- **The lead ends a member.** The CLI refuses a verb that acts on a console
  when it is asked from inside a console, and a close loses the
  conversation of a vendor that cannot continue it.
- **The lead answers a member's permission prompt.** D13 stays: the
  operator goes to the console. No console is launched with an autonomy
  flag, and the guard only denies.
- **The lead starts a run for one issue, and the daemon posts the run's
  result in the squad chat.** Not rejected, but later, in its own ADR. It
  would give squad work the verify gate and the review gate (ADR-0077).
  Read on 2026-12-25, it needs what is not built: an issue taken by one
  run only (#786); a branch mode that works in a Checkout (ADR-0058,
  #788); a run that the daemon starts with an issue, a model and an
  effort; a final result of the run as data, with a usage limit apart from
  "not green", and a fact for a run that was killed; runs that the daemon
  sees outside the registered tree; and the review gate itself (#676). A
  run also takes only a forge issue, and closes it when it is green. Until
  then the lead asks the operator (D11).

- **An `ack` tool, called by the agent for each mention.** One open tool
  studied does this (read 2027-01-02). It costs a call for each mention, and
  an agent that forgets it gets the mention again. The end of the turn gives
  the same fact (D24).
- **A thread that anyone closes and opens again.** In the same tool it is the
  only sign that work is finished. Here the squad request is that sign, and two signs
  could disagree (D24).
- **The agent says up to which message it has read.** The daemon already
  knows what it delivered (D24).
- **Every member named in a message that asks owes an answer** (this ADR before
  2027-01-02). "The lead already approved it, @lead" opened a squad request on the
  lead (D24).
- **Unique console names inside a fence.** It changes ADR-0066, and a drag
  into a fence would be refused because of a name (D24).

- **MCP as the only way in of the first version.** In the same dialogs it gave the
  same result as the CLI, with fewer permission questions (7 against 14), but it needs
  the MCP host first (D6, D27).
- **A Claude channel as the door.** It took an alert into an open turn and the agent
  ignored it, and a channel of our own needs a development flag (D27).
- **Only the lead is told that its squad requests are done** (this ADR before
  2027-01-02). Another member that asked and ended its turn was never woken.
- **Type the squad alert when a timer says that the turn is over** (this ADR before
  2027-01-02). The turn may be waiting for a permission (D5).
- **Build all of D1 to D26, then look.** Too much would be fixed before one
  real conversation (D27).
- **The name is the agent's only if the operator types it.** With many
  consoles the operator does not name them (ADR-0066), and `fincal-1` says
  nothing in a chat (D25).
- **An agent may change its name at any time.** Mentions and plans written
  before the change would name nobody (D25).
- **Any picture as an avatar.** It needs an upload, a size rule and a store,
  for a decoration (D25).
- **A list of threads in place of the chat, or the chat as a window inside the
  fence.** Mockups of both were shown on 2027-01-02. The operator chose a chat
  like the ones people already use; a window takes room from the consoles and
  does not fit a phone (D26).

## Compliance

- D1: not checked by code: not built yet; a planned check that no run argv
  (`crates/ralphy-cli/src/run/`) carries the squad MCP config or the
  console token variable, and a planned test that `ralphy run` removes
  `RALPHY_SQUAD_TOKEN` and `RALPHY_SQUAD_URL` from its environment.
- D2: the rule: the fixture
  `ui-tests/fixtures/api-desk--fence-membership-cases.json`, read by the
  Rust test of `desk/membership.rs` and by `ui-tests/wb-geometry.test.mjs`.
  The squad part: not checked by code, not built yet; a planned check that
  no squad route reads membership from a request body.
- D3: not checked by code: the deny rule lives in per-console vendor
  settings; a test of the Claude console spec will pin it.
- D4: not checked by code: not built yet; a test that the squad alert text and
  the hook replies never contain a squad message's text will pin it.
- D5: not checked by code: the vendor ways in need live CLIs; the squad alert
  text will be one constant. Planned behaviour tests: an answer alerts its
  asker, an alert with no turn after it is shown as not delivered, a new session of
  Codex gets its first alert typed, a member that is `waiting` or `unknown` gets nothing typed, and a
  background task does not hold an alert.
- D6: not checked by code: not built yet; planned tests that every squad
  route refuses a request without a console token on a loopback bind, that
  a console token is refused on every other route, and that no run argv or
  environment carries `RALPHY_SQUAD_TOKEN`.
- D7: not checked by code: not built yet; the tool list will be a Rust enum,
  matched exhaustively, and the MCP tool list and the CLI subcommands are
  both built from it.
- D8: not checked by code: needs live vendors; the live checklist covers it.
- D9: not checked by code: the fold is pinned by the shared fixture of
  ADR-0059 (`agent_state.rs`), a behaviour test; the event-stream source
  will join the same fixture.
- D10: not checked by code: not built yet; planned behaviour tests that a
  plain reply leaves a squad request for a result open, that a squad request on an ended
  member is overdue at once, that a result after a withdraw is stored, that
  a squad request for a result pauses and a circle of them does not, and
  a table test of the order of the fence states.
- D11: not checked by code: the desk apply code will refuse a second lead,
  pinned by a behaviour test.
- D12: not checked by code: not built yet; a planned test that launching
  a squad console for each vendor leaves `git status` of the checkout
  empty, that the charter is never sent as a user turn, that an edit in one
  squad leaves the template and the other squads as they were, and that the
  duty *lead* cannot be deleted or renamed.
- D13: not checked by code: a behaviour rule of a feature not built yet.
- D14: not checked by code: not built yet; a planned test that the tool
  refuses a console whose kind is an agent.
- D15: not checked by code: not built yet; a planned test that a reply
  marked *result* past either limit is accepted.
- D16: not checked by code: not built yet; planned tests that a compaction
  keeps every open thread (D24), and that a
  message or attachment over its cap is refused with the reason.
- D17: removed; nothing to check.
- D18: not checked by code: a documentation duty.
- D19: not checked by code: the ADR-0040 inventory is reviewed by hand.
- D20: not checked by code: not built yet; a planned test that a join
  writes no squad message and sends no squad alert.
- D21: not checked by code: not built yet; the rule will be a Rust enum,
  and a planned test that a member of a *through the lead* fence sees only
  the lead and cannot write to another member.
- D22: not checked by code: not built yet; planned tests that the peer
  side opens no connection to the fence's daemon, keeps no squad fact, and
  refuses a call at once while the socket is down, and that a work order for a
  peer with no branch is refused.
- D23: not checked by code: not built yet; a planned test that a console
  moved into a fence gets no token until it is relaunched, and that a move
  never starts a relaunch.
- D24: not checked by code: not built yet. The intent will be a Rust enum,
  matched exhaustively. Planned behaviour tests: an answer that fits two
  squad requests closes none; a *result* that fits two is refused; a reply to a moved
  thread is refused once and only once; a session that ends before its turn
  gives the mention back; two consoles with one name get two different names in the squad; an
  erase leaves no byte of the text or the attachment in the store.
- D25: not checked by code: not built yet; planned tests that a second
  `name_set` is refused, that a taken name and an animal outside the list are
  refused, and that a relaunch keeps both.
- D26: not checked by code: not built yet; a planned browser check of the
  panel beside the consoles and on a phone.
- D27: not checked by code: manual, the scope is reviewed in each PR.

## Amendment 2026-12-05: letters become the squad chat

Nothing of this ADR is built yet, so the rules are changed in place. Private
letters between two agents become one **squad chat** per fence, with
threads and **mentions**, which the operator joins from the ADE. Changed:
D3 (the chat, mentions, the operator as author), D4 (a squad message is a
tool result), D5 (a mention alerts), D7 (the tools `chat_post`, `chat_read`,
`attachment_read`, the narrow default read, visibility, `ask_human` as a
mention of the operator), D10 (a squad request opens on *expects a reply* and closes
by a reply in the thread), D11 (the stall message mentions the lead), D13,
D15, D16 (attachments, which close #1172), D20, D21 and D22. The rejected
options gain private letters, a message that alerts everyone, and a task
board.

## Amendment 2026-12-06: the lead, whoami, and the charter outside the checkout

Measured on six vendors with a fake squad server (headless runs, 2026-12-06).
Changed: D3 (`@name` in the text is a mention; *expects a reply* with no
mention is refused; a vendor's own sub-agents are off inside a fence), D4
(the author's duty in each message), D5 (a plain mention starts no turn), D7
(the `whoami` tool; an empty `chat_read` tells the agent to end its turn),
D11 (the lead does not change code, and hears once when its squad requests close),
D12 (the charter by a door a compaction does not drop; Ralphy never writes
into the checkout; duties under `~/.ralphy/duties/` by default), D19 (S2 per
vendor; Cursor joins by a plugin once S3 and S4 are measured) and D20 (the
lead's note is the squad plan). The rejected options gain a folder per lead
and mentions that never wake.

## Amendment 2026-12-25: work has a result, and a squad request follows the member's state

The ADR said how the members of a squad talk, but not how work that one
member gives to another is finished, taken back or lost. Read on
2026-12-25 in the code and in one desktop tool that hands work to agents;
nothing was run. Changed: D1 and D6 (`ralphy run` removes the squad
variables), D3 (the daemon may be an author; *expects a result* needs a
mention), D5 (a message of the daemon starts a turn for an idle member; the
stall message of D11 was a plain mention, which started none), D7 (the
marks *expects a result*, *result* and *withdraw*; the repo and tree of
each member), D10 (rewritten: what closes a squad request, the withdraw, a deadline
that follows the member's state, a squad request that is overdue at once, the alert
after a usage limit, the order of the fence states), D11 (the stall message
wakes the lead; the lead asks the operator for a member, an end or a run),
D12 (one member that writes per tree), D15 (a result is never refused) and
D16 (the squad request events). The options gain the rules this replaces, a task
kept by the daemon, a lead that starts or ends consoles, and a lead that
starts a run, which is later work with its own ADR.

## Amendment 2027-01-02: the shape and the states of a squad message

The ADR gave the rules of a squad message in prose, and no shape for it. Read
on 2027-01-02 in the documents and decisions of one open chat tool for
agents; nothing was run. New: D24 (the fields, one intent, `to` apart from
`@name`, `reply_to`, a thread that moved, the states of a mention, no state
for a thread, the name of a member, no edit). Changed: D3 (what a mention is), D5
(one squad alert for everything unread, at most two for each mention), D7 (the
fields of `chat_post`; `chat_read` delivers), D10 (an answer closes the
squad request of one message; the pause; the operator may withdraw any squad request) and D16
(the new events). The options gain the rules this replaces or rejects.

Also new: D25 (the name and the animal of a member) and D26 (the squad panel).
D7 gains `name_set`. D12 says that only the operator gives a duty, and gains
the templates, the edit for one squad and the reserved lead.

After an independent review the same day: D5 (six causes start a turn; an
answer and the operator are two of them; nothing is typed while a question may
be open; no second timer), D3 and D7 (an answer reaches the one that asked),
D8 (*inactive*), D10 (a plain mention never makes a squad stalled), D11 (every
author hears), D15, D16 (a format that can grow), D18 (the operator's name on
loopback), D23 (who is a member) and D27 (the first version). A thread can
become a work item by ADR-0112 D16.

The same day four terms of this ADR changed, in every section, because a term
must be clear when it is read alone: *wait* is now **squad request**,
*doorbell* is **squad alert**, *talk policy* is **squad rule**, and the
member is a **squad member**.
