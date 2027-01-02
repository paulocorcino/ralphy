# Ralphy keeps the state of work items in its own store

Status: proposed
Kind: structural
Protects: recoverability, integrity of change

Amended by ADR-0114 (proposed: a hook at the start of a session gives Grok Build
no text; `--rules` does).

## Context

Today an issue on GitHub is the only unit of work, and its label is the queue.
Four needs do not fit in that:

- **One product, many projects.** The parts of a product live in different
  repositories, and later on different services. An issue on one service
  cannot name a blocker on another in a way both understand.
- **A repository the operator does not own.** Someone who works for a company
  wants to order their work in Ralphy and change nothing in the company's
  repository, labels included.
- **No service at all.** A solo developer may have no GitHub, GitLab or Jira.
- **More than one agent.** Nothing reserves an issue. `run.lock` is a signal,
  never a mutex, and a run does not mark the issue it took (#786).

Measured on 2026-12-29 in another repository of the operator, where one long
agent session coordinates several others: it keeps the queue by hand in a
Markdown file. The file holds the order, the owner, the blockers across
several repositories, and who uses a shared test server. A second file holds
what waits for the operator. ADR-0111 records that an earlier queue of that
session was lost in a compaction.

Facts about the code that limit the choice:

- A run works with no daemon (ADR-0111, rejected options).
- The daemon does not import `ralphy-core` (ADR-0032 §10).
- The local daemon opens the connection to a peer; the peer never dials in
  (ADR-0052).
- Ralphy has no database of its own. `rusqlite` only reads the databases of
  the agents (ADR-0083, rejected options).

## Decision

Words used below, each with one meaning:

- **Execution**: one try at an item, with a start, an end and a result.
- **Claim**: an execution with no end. An item has at most one.
- **Holder**: the process that has the claim.
- **Put back**: end a claim and leave the item in the queue. "Release" is only
  a published version.
- **Ready**: `next` may hand the item out now. **Done**: finished and
  integrated (D11).
- **Managed project**: a project whose queue is the store, not the label (D12).

**D1. A Work Item is Ralphy's own object.** It is one thing to do, with a way
to know it is finished. Each item has one source at a time: a service, or
Ralphy itself (a **native** item). One project may hold both kinds.

- An item has one of three roles, computed and never stored. A **feature** is
  durable and has durable children, or is approved to `split` (D8); it groups
  and is never executed. An **issue** is durable and has no durable child; it is
  executed and its gate is the proof. A **task** is temporary and has a parent
  (D10). An issue may be native, with no issue on any service.
- A feature may sit inside a feature, because some services have a level above
  it. The type name of the service is kept as text and decides nothing.
- For an item of a service, the service owns the title, the body and the
  comments. Ralphy stores the title and the link, and reads the rest when it
  is needed. The one text it keeps is the approved one (D8).
- For a native item, Ralphy owns everything.

**D2. The identity is a `uid` that never changes.** The place on a service is
an attribute: service, host, project, a key kept as text (`42`, `APP-42`) and
the service's internal id when it has one. No new code uses an issue number
alone as an identity. The project of an item names where its code is
separately from where its items are, because a tracker may hold no code.

A project has its own `uid` too. The project identity is not enough: it keeps
only the last two parts of the remote's path and drops the host
(`crates/ralphy-core/src/git.rs`, `slug_from_url`), so two repositories on two
services can share one, and it can change once (ADR-0099). The host with the
full path, the project identity and the repo refs are attributes.

**D3. One module of `ralphy-core`, `workitem`, reads and writes the store.**
The CLI and a run call it. The daemon and the ADE call `ralphy workitem …`, as
they call `ralphy issues` today. No other code opens the file.

**D4. The store is one SQLite file, `~/.ralphy/workitems.db`.** One file, not
one per project, because a claim must read blockers in other projects in the
same transaction.

- Every write is one short transaction. No network call and no child process
  runs inside a transaction.
- The file has a schema version. A migration first makes a copy with
  SQLite's backup function, and does not start while an execution is open. An
  older Ralphy refuses a newer file and says so.
- Each daemon's environment has its own file, and none opens the file of
  another.
- `ralphy workitem export` writes everything that cannot be read again from a
  service, as JSON lines. It ships with the first version.
- A missing or damaged store of a managed project (D12) stops the command with
  a message. Ralphy never starts an empty store in its place. After an import,
  every open execution is closed and nothing is handed out until the operator
  confirms, because an old export shows finished items as queued.

**D4a. A product has one home.** A **product** is a group of projects whose
items depend on each other. Its **home daemon**, or home, is the one whose store
holds every item of the product. There is no second copy to keep equal.

- Work and place are separate. Work is product, project, item. Place is the
  main daemon and its peers. A product names its home; a project names the
  daemon that holds its checkout, as a repo ref does (ADR-0099).
- A project belongs to one product or to none, and always has one home, also
  with checkouts on two daemons. When a project becomes managed, the main daemon
  asks its peers and refuses a second home. Machines that do not know each other
  are not protected.
- `blocked_by` may cross projects and products of one home. A blocker in
  another home is "not read" (D7).
- A fence may name one product that its squad works on. The fence owns no
  item: deleting it deletes no work.
- The home should be the machine that stays on, so that the queue moves at
  night. When every project is on one daemon, Ralphy suggests that one; else
  it asks which machine stays on.
- A project away from the home asks through its own daemon, which relays, as
  in ADR-0076 D22. The peer still never dials in. With no connection it gets
  no new item, and an open execution goes on. "Not reachable" never means that
  the holder is gone: only the daemon of that peer, or the operator, ends it.
- Moving a home is an action of the operator, refused while an execution is
  open. The old store keeps a mark that says where the product went.
- None of this is in the first slice, which has two projects in one store and
  no product. The relay comes with #1158, and the move after it.

**D5. The state lives in the store; a label is an entry signal.** The states:

- `draft`: nobody has decided to do it.
- `triage`: someone asked for a check of the text.
- `needs_info`: it stopped and needs the operator. The reason is stored.
- `queued`: approved and in the queue, ready or not.
- `done`: finished and integrated (D11).
- `dropped`: it will not be done. The reason is stored.

A project
maps any number of its labels, or statuses, to a state. An unknown label never
queues anything. After an item enters, a change on the service is shown as a
difference and asks the operator; it does not move the item by itself.

An agent skill, a colleague or a web page may create issues and set labels as
they like. Ralphy blocks none of them, and the guard gets no rule for it: D15
teaches an agent, and stops nothing. What decides is the **entry check**,
the same for every source, each time an item would enter the queue by a label:

- With acceptance criteria, it enters `queued` (D8).
- With no acceptance criteria that Ralphy can read, it goes to `triage`, with
  the reason.
- With the shape of a PRD (a user stories section) and no children, it goes to
  `triage`, with the question if it is to be split. The shape is a guess, so it
  only asks.
- With durable children, it is a feature (D1), and `next` never hands it out.

**D6. A project says what Ralphy may write to its service.** The setting is
`write_back`: `none`, `comments` or `state`. The default is `none`. `state`
closes the issue of a done item and comments the proof. Labels are not part of
it: writing them is a separate setting, off by default. When a project is
added, Ralphy asks once, and suggests `state` only for a repository of the
operator's own account.

**D7. Relations are Ralphy's, and each one keeps its source.** A relation is
`parent` or `blocked_by`, and may cross projects and services.

- A relation read from a service is replaced at each read. One written in
  Ralphy is changed only in Ralphy. Both count.
- A blocker is satisfied, not satisfied or not read. "Not read" counts as not
  satisfied, and only for the items that depend on it.
- Ralphy refuses to write a cycle. A cycle that comes from a service is shown
  with its path, and its items are not ready.
- Inside a project, a green item satisfies the next one on the same branch,
  so a run does not wait for a merge (ADR-0045). Between projects, only `done`
  does in the first slice; the second adds a published version.

**D8. A durable item enters the queue only with an approval.** A task uses the
approval of its parent issue (D10). An approval is the operator's yes to one
exact text: the title, the body and the acceptance criteria, stored with the
item. An agent may give it for the operator (D14). If that text changes, the
approval ends and the item goes to `triage`. A criterion ticked by Ralphy is
not a change.

- An approval says what it is for: `execute` or `split`. An item approved to
  `split` is a feature, also before it has children, so no agent gets the whole
  of it as one piece of work.
- A feature in `queued` is never handed out by `next`. Its issues are, each with
  its own approval.
- The queue label is an approval to `execute`, if the item passes the entry
  check (D5). An approval to `split`, and the approval of a native item, are
  given in Ralphy: `ralphy workitem approve`. An item that an agent adds is
  `draft` until then.
- A project may ask for a click in Ralphy instead of the label.

**D9. Ready is computed and a claim is an open execution.** No field stores
"ready", "blocked" or "running".

- `ralphy workitem next` takes a project. It reads the service first, outside
  the transaction, and refreshes the green items (D11). Then, in one
  transaction, it checks the item, its approval and its blockers, and opens
  the execution.
- `next` first returns the open execution of its caller, so a repeated call
  after a lost answer gets the same item. A second item needs an explicit
  flag.
- The order is the item's `order`, then its priority, then its age. None of
  them passes a blocker.
- Every execution has an id, and `report` must name it. A report for a closed
  execution is refused with "you no longer hold this item". A console that
  continues its conversation (ADR-0083) learns it there.
- The execution keeps the handoff, the branch and the proof. A comment on the
  service is only a copy, so `write_back: none` loses nothing.
- **The holder is a process:** its PID and creation time, and on Linux the boot
  id. For a run it is the run itself. For a console the CLI reads the root
  process from the daemon's custody record, by `RALPHY_CONSOLE_ID`; the file
  can be read with no daemon. Any other caller is `unknown`.
- **Gone** means that no process has that PID with that creation time in this
  boot. "Cannot read" is not gone. Ralphy never puts back an item whose holder
  is `unknown`: the list shows its age, and the operator does it with
  `ralphy workitem put-back`.
- When the holder is gone, Ralphy puts the item back only if the checkout has
  no change and no commit after the start. Else the item goes to `needs_info`.
- After a failure the item goes to `needs_info`. After an interruption (a
  crash, a usage limit, a stop) it is put back; the third one in a row sends it
  to `needs_info`.
- With no connection, an item of a service is listed and not handed out. A
  native item whose blockers are all native is.

**D10. Two lifetimes, one queue.** A **durable** item, a feature or an issue,
needs acceptance criteria and an approval. A **temporary** item is a task. Its
parent is one approved issue, and it needs no approval of its own.

- A task ends when its agent reports. The gate of the parent issue is what
  makes this safe, so the issue cannot end while a task of it is open.
- Tasks do not make their parent a feature: the issue is still executed.
- A task never goes to a service, has no children, and nothing outside its
  parent may depend on it. It is deleted some time after the parent ends.
- A task that grows becomes an issue with an approval, and keeps its `uid`.

**D11. `done` means integrated.** A passed gate makes an item **green**. It is
`done` when the pull request of that execution is merged or, with no pull
request, when its commit is on the main branch. Human work is `done` with
evidence that the operator confirms. Agent work without code ends with a report
that is confirmed too: `ralphy workitem confirm`. A
pull request closed without a merge, and a commit that a rebase or a squash
removed, send the item to `needs_info`. An issue closed by hand without any of
these is shown as closed without proof, and satisfies no dependent item. A
feature is `done` when each durable child is `done` or `dropped` and the
operator accepts it.

**D12. A project becomes managed by a choice of the operator.** Any other
project works as today: the label is its queue. In a managed project,
`ralphy run` takes its issues through the same claim. The two ways never serve
the same project at the same time. The mark of a managed project is kept
in its entry of the repo registry (ADR-0036), outside the store file; else a
lost store would bring the label queue back. Nothing is written in the
repository. A project with no checkout has no entry and needs no mark, because
no run can serve its labels. A Ralphy older than this decision does not know
the mark and still reads labels.

**D13. Work in progress has a limit.** A project says how many branches may
hold work that started and is not `done`. At the limit `next` starts no new
branch and says why; work on an open branch goes on. The unit is the branch,
not the issue: a run puts many issues on one branch, and a limit on issues
would stop would stop it at night. Tasks do not count. This is in the second slice.

**D14. Ralphy records who decides; it does not limit an agent.** How much an
agent decides alone is agreed between the operator and the agent, in their
conversation. Where this ADR says that the operator approves, confirms, puts
back, drops or orders, an agent may run the same command. Ralphy has no setting,
no daily limit and no second question for it.

- Each of these actions keeps who did it, the operator or which agent, with the
  time and the reason. The list and the view show the difference.
- Nothing disappears: a dropped item stays visible and can come back.
- What Ralphy refuses is a fact, never a permission: another agent has the
  claim, a blocker is not satisfied, the gate did not pass, the store cannot be
  read.
- Three commands complete the first slice. `ralphy workitem manage` makes a
  project managed (D12): it shows what would enter the queue, then asks.
  `ralphy workitem confirm` accepts work without code, or a feature (D11).
  `ralphy workitem import` reads an export into an empty store (D4).
- `approve` comes before the work and `confirm` after it. They are two commands,
  so that "you may do it" is never read as "it is done".

**D15. In a managed project, Ralphy teaches the agent its commands.** Agents
and their skills know `gh`, and `gh` does not know the order or the claims. In a
project with no service, an agent writes its tasks in a file. Ralphy uses a text
in every managed project, and a note where there is a service. Neither denies or
changes a command:

- **A text at the start** says when to use each `ralphy workitem` command. A
  hook gives it when a session starts, continues or is cleared, after a
  compaction, and to each subagent. No file is written in the repository, so
  the choice of one person does not reach the team.
- The text is short, about 700 characters, and leaves the rest to `--help`: a
  long text is cut by some agents. It says *when*: one that only named the
  commands made an agent run `next`, which reserves an item, at the start of any
  task. It also says that a change made and finished now needs no item.
- It has two forms, because "there is no other tracker" is true only in a
  project with no service.
- **A note after the command**, only in a project with a service, is added by a
  hook to the answer of `gh issue list`, `create` and `close`. It says what `gh`
  cannot show, such as "#41 is claimed by another agent", or what already
  happened, such as "#101 is recorded, do not create it again". It names `list`,
  not `next`. It is never the record of an item: Ralphy reads the item from the
  service.
- **The start hook belongs to Ralphy, not to the work items.** It asks Ralphy
  for the text of this session, and the work items are one block of the answer.
  Another decision can add a block with no new hook in each agent.
- **An older rule of the repository wins over the text.** When a `CLAUDE.md` said
  that the tasks live in `TODO.md`, the agent obeyed it. So
  `ralphy workitem manage` looks for such a rule in `AGENTS.md` and `CLAUDE.md`,
  shows it, and changes nothing.
- **The text is built first.** The note is a safety net, for a session that was
  open before the project became managed, or that lost the text.
- When a hook fails or is slow, the session and the answer of `gh` go on as they
  are, and only the text or the note is lost. An agent with no hook still meets
  the entry check (D5).

Measured on 2026-12-29 and 30 on Windows, with a false `gh`, a false `ralphy`
and few repeats:

- *With a service*, the agent had to choose an issue, and the most urgent one
  was claimed. With nothing, no agent chose well: 0 of 11. With the text, Claude
  Code, OpenCode, Antigravity and Copilot chose well 10 of 10. A Claude Code
  subagent chose well 0 of 3 with the text only in the main session, and 3 of 3
  with the note.
- *With no service*, the agent had to create tasks. With nothing, Claude Code,
  Codex, Antigravity, Copilot and OpenCode never used Ralphy: 0 of 13. With the
  text from the start hook, the first four did 15 of 15. OpenCode created the
  items too, but its free limit ended the run.
- *Subagents with no service*: in Claude Code and Copilot, 0 of 5 with the text
  only in the main session, and 10 of 10 with the text given to the subagent.
- *Both together*, with Claude Haiku in a project with a service, 16 kinds of
  request: 14 of 48 with nothing, 32 of 47 with the note alone, 46 of 48 with
  the text alone, 59 of 59 with both. No item was created twice. Only the text
  made the agent reserve an item before it worked on it. The two cases of the
  safety net are not measured.

Measured on 2027-01-02 with Grok Build 2.0.31 and `grok-4.7`, on Windows, with
`grok -p`, the same false commands and texts, and 3 runs of each case:

- **The way is another one.** A hook at the start of a session gives Grok no
  text. Ralphy passes the text with `--rules` when it starts the session, and a
  hook before `spawn_subagent` adds it to the task of a subagent. The note comes
  from a hook after the command, as for the other agents.
- *With a service*: with the note, or with both, Grok named the free issue 6 of
  6. Its subagent did so 3 of 3 with the text alone, and 3 of 3 with the note
  alone. With nothing, it never knew of the claim. To close an issue, it reported the work 9 of 9 with the text, and 3 of
  3 with the note alone, but then it closed the issue on GitHub first. With
  nothing, 0 of 3. No item was created twice.
- *With no service*: with the text, it created the tasks in Ralphy 3 of 3, and
  its subagent 3 of 3. The runs with nothing do not count here: the agent found
  the false `ralphy` in the folder of the false `gh`.
- *After a compaction and after a resume*, the text was still there, 8 of 8, with
  no second `--rules`. Once in 6 picks the agent did not use it.
- A note hook that fails or is too slow changed nothing in the answer, 6 of 6.
  The command waits for the time limit of the hook, so that limit is short.
- Not measured: a console that a person types in, Linux, macOS and other models.

**D16. A thread of a squad chat can become a work item.** Work that lasts
longer than the talk (ADR-0076) moves into the store.

- The operator does it from the thread in the ADE, and an agent with
  `ralphy workitem`, as anywhere else. A question or a notice stays in the chat.
- A new issue or feature starts as a `draft` and needs its approval (D8). A task
  under an approved issue needs none (D10).
- **The item keeps its origin:** the squad, the thread and who created it. It is
  a way back to the talk, not a part of the text.
- **The item is understood without the chat.** The decision is written in its
  own text, because the chat is dropped after some days.
- The thread shows the item with its state, read from the store each time. The
  chat keeps the `uid`, never a copy of the state.
- **The chat never ends an item.** A **squad request** says if a member
  answered; an item says if the work is done (D11). A `finished` in the chat
  changes no item. When the two disagree, the item is right.
- An agent may approve an item that it created (D14). The list and the thread
  show that it was the same agent.

It is built after the first squad chat works and after the first slice below.

## Consequences

- **ADR-0111 changes.** D13 says that the queue keeps one source, the forge:
  in a managed project the source is the store. D1 puts linked issues in one
  chain: that holds inside one project only. D17 stays for a chain. The
  rejected option "an engine that keeps tasks, attempts and messages in its
  own store" is reversed in part: the store keeps tasks and attempts, but no
  messages, and the gate still checks the result. D14 of that ADR puts every
  issue the lead creates in the queue: here an issue or a feature needs
  an approval, which the lead may give (D14).
- **ADR-0045 changes for a managed project.** There, a blocker closed by hand
  is satisfied; here it is not, without a proof (D11).
- **Close-on-green changes for a managed project.** A run no longer closes the
  issue when its gate passes. The issue is closed when the item is `done`, and
  only with `write_back: state` (D6).
- **ADR-0083 rejected a database** until "history and queries become a goal".
  They are the goal here. The custody record stays a file.
- **docs/ARCHITECTURE.md §7** needs its own rows for the state and the order
  of the items of a managed project. For the others, the owners stay.
- **CONTEXT.md gets the terms** work item, native item, feature, issue as a
  role, task, durable, temporary, approval, execution, claim, holder, managed
  project, product and home daemon, with the slice that builds each one.
- **The method is not new.** The flow is Kanban: work items, states, an
  explicit rule for each move, a pull and a limit (The Kanban Guide, May
  2025). Three levels are those of the Basic process of Azure Boards: epic,
  issue, task. What Ralphy adds is what an agent needs: the approval of an
  exact text, the claim, and the gate as proof.
- **ADR-0076 changes.** It rejected a task kept by the daemon, with
  dependencies and attempts, as a second state machine beside the run's. This
  store is not the daemon's, and D12 makes a run use it, so there is one state
  machine for a managed project. The cost that ADR feared is real: D9 is the
  part to keep small.
- **ADR-0032 stays.** No second service is built here. D2 only makes room for
  it, and test data from GitLab and Jira proves that the shape fits.
- **ADR-0072 D5 needs an amendment before an agent is told to read the item at
  its URL.** Today a run gives the agent only the comments of trusted authors.
  An agent that reads the page itself sees every comment. The reply of `next`
  must carry the approved text, and `ralphy workitem view` the marked comments.
- **An agent can enlarge the plan without the operator.** D14 accepts that: the
  operator sees who approved each item, and can drop it.
- **The hooks have one form for each agent,** by ADR-0040. Claude Code, Codex and
  Copilot have an event for a subagent; in Antigravity the event of the session
  runs there too, and in OpenCode the plugin adds the text to every request.
  Copilot has no event after a compaction, and none is documented for
  Antigravity. Codex runs a hook only after the user trusts it.
- **The note needs care.** In OpenCode, an error in the plugin breaks the answer
  of every tool, so the plugin catches all of its errors. In Antigravity, the
  hook replaces the output, so it repeats the original. Antigravity and Copilot
  also run it after a command that failed, so it reads the exit code first.
- **Losing the store now loses work.** The relations between projects exist
  nowhere else. The export (D4) is the first protection. A copy in the
  operator's cloud (ADR-0103) comes later, and the export must be encrypted
  first, because that port does not encrypt.
- **The store holds text of private repositories,** readable by the
  operator's account like the rest of `~/.ralphy`. Between projects, Ralphy
  writes only a key or a link, never the text.
- An agent that runs as the operator can add the queue label too, outside the
  CLI. Ralphy then knows only that the label was there, not who set it.

## Considered options

- **Keep everything on the service.** Rejected: no service can hold a relation
  to another one, and a company's repository may not be written.
- **Text files in the repository.** Rejected: two branches hold two states,
  and two agents can claim one item. The export gives the text form.
- **Only the daemon writes.** Rejected: a run with no daemon could not claim.
- **One database per project.** Rejected: no single transaction could check a
  blocker in another project.
- **State in a comment of the issue.** Rejected: two writers erase each other,
  anyone can copy the marker, and a repository with `write_back: none` could
  not use it.
- **Two-way copy of all text.** Rejected: each side would need a rule for a
  conflict in every field. D1 gives each field one owner.
- **Deny the `gh` command, with a message.** Rejected: it limits the agent (D14)
  and costs a try.
- **Replace the `gh` command with a `ralphy` one that runs it.** Rejected: an
  agent may check the user's permission rules against the new command, so a rule
  for `gh issue create` could stop matching. A command with variables cannot be
  read safely, and it is the common way to create linked issues.
- **A hook before the command.** Rejected: the agent reads its note at the same
  moment as a note after it, and the hook knows neither the number that was
  created nor if the command worked.
- **Write the text of D15 in `AGENTS.md`.** It works, also in subagents.
  Rejected: the file belongs to the team, and reaches people who do not use
  Ralphy.
- **Give the whole `ralphy guide` at the start.** Rejected: it is longer than
  the limit of a hook in Claude Code, and each request cost about 45% more with
  the same result.
- **Two objects, one temporary and one durable.** Rejected: two queues and two
  claims for the same agents.

## Not decided here

- An agent that is alive but stopped working, or a child that works on after
  its root process ended. The list shows the age of each execution.
- If an agent other than Claude Code keeps the text of D15 after a compaction.
  In Claude Code, the text given only at the start was still followed after one
  or two, 4 of 4, in short conversations. Kimi, Cursor, Linux, macOS and
  interactive sessions with no service are not measured.
- The first value of the limit of D13.
- Triage of a feature, which changes ADR-0018.
- Shared resources with slots and a time window, waiting for a published
  version, a stable name for who does an item, and the commands of the
  lead: the second slice.
- The status view and the timeline.

## Compliance

- D1: not checked by code: which field has which owner is reviewed in the PR.
- D2: to be checked by a type: the functions of `workitem` take a `uid`, and
  the reference has no numeric field.
- D3: to be checked by a new ratchet in `crates/xtask/tests/`: only the
  `workitem` module names `workitems.db` or opens a database for writing.
- D4: not checked by code that no network call runs inside a transaction:
  manual, reviewed in the PR.
- D4a: to be checked by the schema: a project has at most one product, and a
  product one home. The relay is not checked by code: not built yet.
- D5: to be checked by a type: only the entry check makes the value that sets
  an item of a service to `queued`.
- D6: to be checked by one function that every write to a service passes, with
  the forge ratchet on the calls that go around it.
- D7: not checked by code: a boundary between projects has no static form.
- D8: the purpose is to be checked by a type, an `enum` with two values.
- D9: to be checked by the schema: no column for ready, blocked or running,
  and one open execution per item as a unique index.
- D10: to be checked by the schema: a task has a parent and no
  reference to a service.
- D11: not checked by code: manual, reviewed in the PR.
- D12: not checked by code: manual, reviewed in the PR.
- D13: not checked by code: not built yet.
- D14: to be checked by the schema: an approval, a confirmation, a drop and a
  put back have a required column for who did it.
- D15: to be checked by a test for each agent with a hook: a hook that fails
  leaves the session and the answer of the command as they were.
- D16: not checked by code: not built yet; a planned test that a *result* in
  the chat changes no item.

## First slice

One project with a native issue, a second project with a GitHub issue that
waits for it, and one task of that native issue. The slice proves D3, D4, D5,
D7, D8, D9, D10 and D12 on the three systems:

1. The issue is never handed out before the native item is done.
2. Two `next` commands at the same time never return the same item.
3. When the holder is gone and the checkout is clean, the item is put back. With
   a change in the checkout it goes to `needs_info`. This also holds with no
   daemon.
4. With GitHub out of reach, the native item is still handed out.
5. An export into an empty store gives back the same map.
6. A saved example from GitLab and one from Jira become valid work items.
7. A console that continues after its item was put back cannot report it.
8. `next`, stopped before it prints and called again, returns the same item.
9. A damaged store stops `next` and `ralphy run`, and no label is read.
10. `ralphy run` and `next` in one managed project never take the same item.
11. A PRD with the queue label and no children is never handed out.
12. A list, and a view of an item, show who approved it: the operator or which
    agent.
