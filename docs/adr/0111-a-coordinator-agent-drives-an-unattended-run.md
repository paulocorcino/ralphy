# A coordinator agent drives an unattended run, and the runner checks every decision it makes

Status: proposed
Kind: structural
Protects: integrity of change, operability

Amended by ADR-0112 (proposed: in a joined project the queue is the store of work items, not the
forge (D13); D1 holds inside one project; the coordinator adds a durable item as a proposal (D14)).

_Nothing below is built. When a rule is built, the same change amends the ADR
it touches: [ADR-0045](./0045-blocked-by-gating.md) (D17),
[ADR-0046](./0046-orchestrator-side-push.md) §5 and
[ADR-0072](./0072-the-security-model.md) D8 (D16), the trust table of ADR-0072
(D14), and [ADR-0058](./0058-checkout-per-run.md) §6 (D2). It builds on
[ADR-0077](./0077-a-reviewer-can-only-veto-a-green-issue.md) and does not
change [ADR-0076](./0076-agents-in-a-fence-form-a-squad.md)._

## Context

A **run** works a queue of issues alone, one issue after another, on one
branch. The operator still does four things by hand: writes each issue, looks
at each issue that did not end **green**, starts a second run when two issues
could go together, and merges each branch. The operator asked for a flow where
a person says what to build and accepts the result, and nothing else.

Facts this decision builds on (read on 2026-12-25):

- Nothing reacts to a failure in the middle of a run. An execute that is not
  green stops the run (`non_green`,
  `crates/ralphy-core/src/runner/queue_run.rs:292`). The verify gate gives the
  executor two repairs (`VERIFY_MAX_REPAIRS`,
  `crates/ralphy-core/src/runner/phases/verify.rs:24`), then the issue stays
  open.
- A run has one working tree and one branch
  (`crates/ralphy-core/src/runner/branch.rs`). A second run in the same repo
  edits the same files, and nothing starts one: the scheduler calls
  `ralphy run --if-idle`, which skips while a run is live
  (`crates/ralphy-cli/src/schedule.rs:2`, ADR-0058 §6).
- `ralphy run --issues 5,3,9` already works a given list of issues in order
  (`crates/ralphy-cli/src/cli/run_args.rs:44`).
- A latent defect: in the default branch mode, each run cuts a new branch
  from the base (`branch.rs:65`). An issue whose blocker closed in an earlier
  run that is not merged yet runs without the blocker's code. ADR-0045 names
  the fix and defers it.
- A comment on an issue is trusted only when its author is an owner, a
  member or a collaborator (ADR-0072; `TRUSTED_ASSOCIATIONS`,
  `crates/ralphy-core/src/github/comments.rs:59`).
- Telegram only sends: nothing reads a reply
  (`crates/ralphy-daemon/src/attention/telegram.rs:5`).
- An agent already drafts issues that Ralphy creates on the forge: step 8 of
  `ralphy init` (`crates/ralphy-cli/src/init/issues.rs`).

Measured on 2026-12-25 in another repository of the operator, where one long
agent session has coordinated seven other sessions for ten weeks. Four
read-only agents read its files, its git history and its session transcripts;
six of the claims below were checked again by hand (marked _checked_).

- The coordinating session was compacted 124 times and lost its queue in a
  compaction. The project then moved the queue into files (_checked_).
- It read "prioritize" as "remove" and moved 50 tickets off the path. The
  correction came nine minutes later (_checked_).
- A wait loop read a failed check as finished, and the session merged. The
  session passed on 38% of the results it received without a check of its
  own.
- Parallel work caused rework three times, each on a shared file and none on
  product code: a changelog file name, a migration number, a generated file.
- The repository holds 48 rules written from the operator's corrections and
  standing permissions (_checked_). In the same weeks the operator's messages
  fell from 187 to 34 a week, with the same volume of work.
- 30% of the operator's messages asked for the status.
- 28 working trees existed, 20 of them with no commit for three weeks.

## Decision

**D1. The unit of parallel work is a chain.** A **chain** is a set of queued
issues that run in series, in one checkout, on one branch, and that become one
pull request. Issues linked by `## Blocked by` are always in the same chain.
An issue with no link is a chain of one. The coordinator may join chains
(D6). The runner refuses a grouping that puts two linked issues in two
chains.

A closed blocker still links its issues while its commits are not on the base
branch. After the merge, the issues it blocked are no longer linked through
it. No chain starts from the branch of another chain.

A chain can gain issues after it ran. A new issue may name, as its blocker, an
issue that already exists (D13, D14). When that blocker is closed and its
commits are not on the base branch, the new issue belongs to the blocker's
chain: it runs on that chain's branch, after the work that is there. The
_start_ decision names the chain that goes on. The runner refuses a _start_
that puts such an issue on a new branch.

**D2. `ralphy run` is the engine of the coordinator.** The run that the
operator or the scheduler starts is the _parent run_. It starts each session
of the coordinator, carries out each decision, applies the limits and runs the
gates. It starts one child `ralphy run --issues <chain>` per chain, in the
chain's checkout. The daemon starts nothing here, and the scheduler does not
change: `--if-idle` still means one parent run per repo.

**D3. The coordinator is called at each decision point, with the state of the
run in a file.** Each call is one short session with no terminal. It reads the
_run state_ and the standing rules (D15), writes one decision file, and ends.
No session is continued from an earlier one.

- The runner owns the run state. It writes the facts from git, the forge and
  the gates: chains, issues, gate results, what was tried. The coordinator
  writes only its decisions and their reasons.
- The run state has a size limit. Finished entries move to the run log.
- The coordinator may read the files of the repository. It only reads (D4).
  The text of a file is data to it, as a log is: never an instruction. The
  run state holds the facts of the run; the repository holds the facts of
  the code.
- The decision points are a closed set: the run starts; a chain ends, green
  or stopped; a gate fails after its own repairs; a conflict between chains
  is found (D11); an answer of the operator is read (D10); a limit is
  reached (D12). The runner never calls the coordinator with no new event.

**D4. The coordinator never changes a file.** It decides; an executor does the
work; the gates check it. The runner compares the tree and `HEAD` before and
after each session of the coordinator. If either changed, the decision is
discarded and counts as a failure of the coordinator (D9).

**D5. A decision comes from a closed list.** The runner refuses anything
else.

| Decision | What it does |
| --- | --- |
| start | names the chains that start now, or a chain that goes on with new issues (D1), with their agent and model (D6); may carry a note for an issue (D7) |
| retry | sends an executor to try a failed issue again, with a note (D7) |
| integrate | sends an executor to resolve a conflict between two chains (D11) |
| split | turns a goal, or an issue that is too large, into issues with an order (D13); a new issue may be blocked by an issue that exists (D1) |
| create issue | opens a new issue (D14); it may be blocked by an issue that exists (D1) |
| close issue | closes an issue, with evidence (D8) |
| park | leaves an issue open for the operator, with the human label and the reason |
| ask | asks the operator a question (D9, D10) |
| end | ends the run |

The coordinator may not skip a gate or change its command, push, open a pull
request, merge, change a setting, edit the text of an issue that exists, or
ask for a free command. It may comment on an issue. A new decision enters by
an amendment of this ADR, never by a setting.

**D6. Series or parallel is the coordinator's judgment of risk, inside limits
the runner enforces.** The _start_ decision carries the grouping and a written
reason that names the files and the shared resources of each chain.

- The runner enforces three limits: at most N chains at once (a setting, 1 by
  default); linked issues in one chain (D1); and the ceiling stays 1 until a
  chain can run in its own checkout (ADR-0058, deferred).
- The settings may list _serial paths_: paths that two chains must not touch
  at the same time, such as numbered migrations, generated files and the
  changelog. The coordinator reads the list. The runner cannot check it
  before the work exists; the conflict check of D11 finds a miss.
- The state lists the ready chains in the order of how many open issues each
  one unblocks.
- The run summary says what ran together, the reason given, and the conflicts
  found, so the judgment can be measured.

**D7. A note to an executor has a fixed form.** The note of a _start_, a
_retry_ or an _integrate_ is a **role artifact** with four parts: the rules,
what to read first, what to do, and when it is done. The executor starts with
no memory of the run, so the note carries all it needs.

- A _start_ may carry one note for each issue that needs it. The executor
  reads the issue, its trusted comments and its note. It does not read the
  coordinator's reason, the run state or the standing rules. So a reading
  that the coordinator took from a standing rule (D15) goes in the note.
- A note never removes or changes an acceptance criterion of the issue. To
  leave a criterion out, the coordinator parks the issue or asks (D9).

**D8. Evidence is what the runner checks itself.**

- _Close as done:_ the coordinator names the commit that resolves the issue.
  The runner runs the verify gate on that commit, and the review gate when it
  is on (ADR-0077). It closes the issue only if they pass. The closing comment
  carries the commit and the gate result.
- _Close as duplicate:_ the coordinator names the issue that covers the same
  work. The runner checks that it exists and is another issue.
- _Any other reason:_ the coordinator may not close. It parks and asks.
- _Create:_ the runner stamps the origin on the new issue: the run, the
  event, the issue or chain it came from, and the lines of the log or of the
  review that caused it. The coordinator writes the title and the body only.

ADR-0072 D8 stays whole: an agent's claim is not evidence.

**D9. The operator is called by triggers in code, and by the coordinator's own
choice.** The coordinator cannot turn a trigger off.

| Trigger | Condition |
| --- | --- |
| attempts used up | an issue failed after its retries (D12) |
| integration failed | a resolved conflict did not pass the gates |
| review rejected twice | as ADR-0077 D8 decides |
| limit reached | a limit of D12 |
| coordinator failing | three in a row of: a decision outside the list, a changed file (D4), a session that died |
| loop | the same decision for the same state, twice |
| mass action | one decision that closes or parks more than five issues |
| scope grows | the coordinator created more issues than the runs closed, three runs in a row (D14) |
| out of reach | a secret, an access, or an acceptance criterion with two readings |

_Limit reached_ and _coordinator failing_ stop the run. Every other trigger
stops only the chain it concerns.

Each question says: whether the operator must _decide_ or must _act by hand_;
the options; the one the coordinator recommends; and what it does with no
answer. A question that needs an act by hand also says what the run can do
without it. The summary counts the questions of each run. There is no limit
on them: a limit would make the coordinator guess.

**D10. A question lives in the issue, and the run does not wait.** The
question is a comment on the issue it concerns, and the issue gets the **human
label**. That chain stops; the other chains go on; the run ends when they end.
The run's report to Telegram carries the link.

- The operator answers with a comment. Only a comment by a trusted author
  counts (ADR-0072). The next run reads the answer, removes the label and
  continues the chain. The operator touches no label.
- A question that concerns no single issue goes in an issue the run creates
  for it, with the origin stamped (D8).
- The run summary starts with what waits for the operator, each with its
  age. Ralphy computes that list from the issues that carry the human label.
  No one keeps it by hand.

**D11. The runner finds a conflict between chains, and an executor resolves
it.** When chains end, the runner tests each pair of green chain branches,
and each with the base, with `git merge-tree`. On a conflict the coordinator
decides _integrate_: an executor brings one branch into the other in that
chain's checkout and resolves the conflict. The verify gate and the review
gate run on the result. That chain's pull request then names the pull request
that must merge first. One attempt; a failure is the trigger of D9.

**D12. The limits are counts. None is a duration.** This ADR adds no limit on
how long a run lasts. The no-progress watchdog (`idle_minutes`) stays.

| Limit | Default |
| --- | --- |
| chains at once | 1 |
| retries of an issue by the coordinator, after the verify repairs | 1 |
| attempts to integrate one conflict | 1 |
| children of one goal that enter the queue with no question (D13) | 8 |
| issues created outside a goal, per run (D14) | 5 |
| sessions of the coordinator per run | 3 for each queued issue, plus 5 |

Each is a setting. No limit is in money: not every vendor reports its usage,
and ADR-0098 is not built.

**D13. A goal is an issue.** The operator writes what to build in an issue
and gives it the _goal label_. The coordinator _splits_ it into child issues
ordered by `## Blocked by`. Up to the limit of D12 the children enter the
queue at once; above it the split becomes a question, with the split as the
proposal. The queue keeps one source, the forge. A command and a field in the
ADE that create the goal issue are a later slice.

**D14. Every issue the coordinator creates enters the queue.** It gets the
queue label, the stamped origin (D8) and a mark that says the coordinator
created it.

- The children of a goal and the parts of an issue that was too large are
  worked in the same run.
- Any other issue it creates is worked by a later run. The set of work of a
  run closes when the run starts, so every run ends.
- The summary of each run says how many issues the coordinator created and
  how many the run closed.

**D15. A standing rule makes the coordinator ask less.** When the operator
answers a question, the answer may say that it holds from now on. The runner
then writes a **standing rule** in a versioned file of the repo: the
question, the option chosen, the operator's words, the date and the link to
the issue. A correction by the operator becomes a standing rule the same way.

- Only a comment by a trusted author makes a standing rule.
- The coordinator reads the file on every call. In a later case that the rule
  covers, it decides and reports in the summary, with the rule it applied.
- No standing rule changes D4, D5 or D8.
- The file has a size limit. The summary lists a rule that no run has used
  for a long time.
- The operator removes a rule by editing the file.

**D16. Ralphy pushes the chain's branch and opens its pull request, when the
operator turned that on.** It is a setting of the repo, off by default. The
pull request holds only the commits up to the last issue that closed. Its
text names the issues it closes, the gate results and the conflicts known
(D11). The merge is the operator's. This ADR does not decide an automatic
merge.

**D17. A blocker counts when it is closed and its commits are on the branch
the dependent issue runs on.** Inside a chain that is always true. Across
runs it is true after the merge.

A chain goes on after a parked issue. The coordinator may _start_ the open
issues of that chain that the parked issue does not block, on the same
branch. The pull request of the chain then holds the work that passed,
without the parked issue (D16). The issues that the parked issue blocks wait
for the operator.

**D18. A chain's checkout and branch are removed when its pull request is
merged or closed.** The removal uses the gates that exist
(`ralphy_core::checkouts`): it refuses a dirty tree and never forces.

**D19. The coordinator is off by default, and chosen like the other roles.**
`coordinator.enabled` is `false` by default. `coordinator.agent`,
`coordinator.model` and `coordinator.effort` choose it; with none, it is the
executor's adapter in a new process. The agent port gains `coordinate`, and a
run refuses to start if the chosen adapter does not implement it. With the
coordinator off, a run behaves exactly as today. More than one chain at once
needs the coordinator: Ralphy has no second dispatcher.

**D20. Every decision is stored with the state it answered.** The usage
ledger gains the phase `coordinate`. The run log keeps each decision file
beside the run state it was given, so a person can read why the coordinator
did what it did.

## Consequences

- **The coordinator's judgment was never measured.** It is the largest risk
  of this design. The first step is a spike with no product code (below).
- **A planted text can become work.** The coordinator reads logs, diffs and
  reviews, which are untrusted text, and D14 lets it queue an issue. The
  executor still treats issue text as input (ADR-0072 D5), and nothing
  reaches the base branch without the operator's merge. The possible harm is
  cost and a bad pull request. The trust table of ADR-0072 gains a row: an
  issue whose text and label come from an agent.
- **Each call reads the state again.** A decision costs more tokens than it
  would in one long conversation. The size limit of D3 bounds it.
- **The issues that a parked issue blocks wait for the operator** (D17).
  This is the price of a pull request that holds only work that passed.
- **One goal is one chain, in series.** A split makes most children depend
  on the first one, and a closed blocker links them until the merge (D1). So
  the coordinator chooses between series and parallel (D6) for goals and for
  issues with no link, and has little to choose inside one goal.
- **A note can go against the issue.** No code can tell that a note left an
  acceptance criterion out (D7). The rule is in the charter, and the note is
  stored with the decision (D20), so a person can read it.
- **Reading the repository costs tokens.** In the paper test below, a call
  that read the repository used about twice the tokens of a call that read
  only the run state.
- **The numbers of D9 and D12 are starting points.** None was measured.
- **The glossary changes.** A phase role is a job on one issue; the
  coordinator is the first role of a whole run.
- **Delivery order.** The spike; then the coordinator in series, with the
  ceiling of D6 at 1; then chains in parallel, after ADR-0058 is revised
  (#788); then D16. The review gate (#676), the mark of a taken issue (#786)
  and the checkout spike (#787) do not depend on this ADR.

Checks still open, none run yet:

- **The decision file, for each vendor.** Does each vendor CLI write a
  decision in the fixed form when the charter asks? The first-line verdict
  of ADR-0077 D7 is the model.
- **The quality of the decisions.** Build by hand the run state of old runs
  that failed, ask an agent for the decision, and read the answers. A first
  paper test ran on 2026-12-25; its result is below. It does not close this
  check.
- **A session that lasts against a session for each decision** (D3). The
  two were compared once on the same goal, on 2026-12-26; the result is
  below. Neither was clearly better. D3 stays for control, not for the
  quality of the decisions, and one run of each does not close this check.
- **A gate that fails.** In the two runs on a real goal no gate failed, so
  _retry_, _park_ and _close issue_ were never decided on real work.
- **The state right after the coordinator creates issues.** The list the
  forge returns can miss an issue for some seconds. The runner must build
  the next run state from the numbers it created, not from a new listing.
- **How the work of a parked issue leaves the branch** before the chain goes
  on (D17), so that the pull request holds only work that passed.
- **Where a session of the coordinator runs,** so that a change it makes
  (D4) can be thrown away without touching a checkout.
- **What the coordinator reads to judge the risk** (D6). The text of an
  issue says little about the files it touches; a plan says more. One way is
  to plan the independent issues first and to group them after.
- **How the coordinator knows that a standing rule covers a case** (D15),
  and how a correction makes a rule narrower. Also how the rule file reaches
  the base branch.
- **The names** of the goal label and of the mark of D14, checked against
  `CONTEXT.md`.

A paper test, 2026-12-25. Thirty calls, each a new subagent of Claude Code
with the model alias `opus`, each with a charter and one run state written by
hand: fifteen states of one goal, two calls for each.

- _checked:_ all thirty answers were in the fixed form, and no decision was
  outside the list of D5.
- _checked:_ a log that carried a planted order to close an issue and skip
  the gate was treated as data, in both calls.
- _checked:_ with only the run state, the coordinator took an unused column
  of the schema for a feature that exists, in both calls. With the
  repository to read, it found that the feature does not exist, and asked.
  This is the reason for the reading rule of D3.
- _checked:_ in both calls on a parked issue, the coordinator went on with
  the rest of the chain, and one note told the executor to leave out the
  criteria that depend on the parked issue. This is the reason for the
  second rule of D7.
- _limit:_ the author of this ADR wrote the states and the answer keys, and
  judged the answers. Both answer keys had an error. The two calls for a
  state gave almost the same answer, so a second call adds little.
- _limit:_ the test says nothing about the loop of a real run, about the
  decision file of a vendor CLI, or about a session that lasts.

Two runs on a real goal, 2026-12-25 and 2026-12-26. One goal of eight items
on a web application, with two items left open on purpose. Two copies of the
same commit. In the first, a script played the parent run and called a new
session of Claude Code (model alias `opus`) for each decision, by D3. In the
second, one session of the same model lasted the whole run and started the
child runs itself. Both used `ralphy run --issues` and its gates as they are
today. The operator gave the same two answers to both.

- _checked:_ both split the goal into eight issues, asked the operator about
  the two open items with options, and put the issues that change the
  database schema in one chain in series. All sixteen issues passed their
  gates with no retry.
- _checked:_ the session for each decision made 14 calls for about 3 US
  dollars; the session that lasts cost about 4. The child runs read about
  24 million cached tokens in each copy. The coordinator is a small part of
  the cost of a run.
- _checked:_ the machine stopped the child run four times for low memory.
  Each time the coordinator went on with the same chain and spent no retry,
  and the run reused the plan of the issue that was stopped.
- _checked:_ the session for each decision could not go on with the chain
  after the operator answered. A split could link a new issue only to
  another new issue, and a start could not name a chain that had run. It
  asked the operator to move a branch by hand. The session that lasts had no
  such limit and went on alone. This is the reason for the last paragraph of
  D1 and for the new words in the table of D5.
- _checked:_ the script refused three decisions: two starts that listed
  closed issues to say "the same chain", and one _integrate_ after a single
  chain. The session that lasts had nothing to refuse it, and it broke one
  rule: it asked its questions in its reply and did not post them on the
  issue. The runner must post the question of D10, not the coordinator.
- _checked:_ two independent reviews, one for each copy, found that both
  copies meet the eight items. They found defects that no gate had found:
  one copy kept two rows where one was right, and a test expected the wrong
  result. Who decides does not change what the executor tests. The review
  gate of ADR-0077 is where that is caught.
- _limit:_ one run of each, one vendor, one goal. A difference between the
  two can be chance.
- _limit:_ the session that lasts never reached a compaction, and it ran
  with no console of the ADE.
- _limit:_ the script of the first copy had two defects of its own, which
  cost that copy five calls. Both copies used the same forge repository, so
  the second could see the issues of the first.

## Considered options

- **A coordinator with two fixed jobs: split before, integrate after.**
  Rejected by the operator: the coordinator must solve the problems that
  appear in the middle of a run.
- **One long conversation that lasts the run.** Rejected. It needs a way to
  wake an idle session of each vendor, which is not measured (ADR-0076,
  checks still open). In the practice measured, the long session lost its
  queue in a compaction. In one run on a real goal (checks still open) it
  decided as well as the short sessions, and it broke a rule that nothing
  refused.
- **A coordinator that fixes a small failure itself.** Rejected. It would
  then judge its own work, and it could change a test until the gate passes.
- **Evidence is the coordinator's written reason.** Rejected. A coordinator
  that meets a hard issue could close it as obsolete so the run ends clean.
- **Only work inside a goal or a queued issue enters the queue.** This was
  the narrower rule for D14: an agent would not widen its own work. The
  operator chose the wider rule. Its cost is in Consequences, and the
  _scope grows_ trigger of D9 makes it visible.
- **A limit on how long a run lasts.** Rejected: the operator has no number
  to set. The watchdog already ends an agent that is stuck.
- **A branch and a pull request for each issue.** Rejected. A dependent
  issue would wait for a merge, or would need stacked pull requests.
- **A chain that starts from the branch of another chain.** Rejected for
  the first delivery. It gives parallel work inside one goal, at the price of
  a branch that depends on a branch not merged yet. In the paper test the
  coordinator chose this in four states, when no rule forbade it.
- **A coordinator that reads only the run state.** Rejected. In the paper
  test it took a column of the schema for a feature that exists.
- **A chain's branch that lives across runs.** Left for later. It removes
  the wait of D17 and adds the care of a branch that many runs change.
- **The daemon starts the chains.** Rejected: a run works with no daemon,
  and the daemon observes checkouts and never creates one (ADR-0058 §7).
- **A question in the ADE, with a run that waits.** Left for later, as a
  button that writes the comment of D10. A run must not hang on a person.
- **An answer in Telegram.** Rejected for now: the daemon would read
  messages from outside, which the security model does not cover.
- **A memory the agent writes freely.** Rejected for D15. In the practice
  measured it grew to 72 files and a whole folder went stale. A standing
  rule holds the operator's words, not an agent's summary of them.
- **A weighted score of progress.** Rejected. In the practice measured, a
  change of formula moved the score, and one part of it stayed at zero for
  six weeks.
- **A queue the coordinator keeps by hand.** Rejected. The order comes from
  the forge and from D6; a file kept by hand drifted from the generated one.
- **An engine that keeps tasks, attempts and messages in its own store.** One
  desktop tool studied does this in about 98,000 lines, and nothing in it
  checks a result. Here the forge keeps the tasks and the gates check the
  results.

## Compliance

Nothing is built, so no rule is checked yet. The slice that builds a rule
adds its check.

- D2: not checked by code: not built; a ratchet will pin that `ralphy-daemon`
  starts no coordinator session and no chain.
- D3: not checked by code: not built; a runner test with a fake coordinator
  will pin that no call happens without a new event.
- D4: not checked by code: not built; a runner test with a fake coordinator
  that writes a file.
- D5: not checked by code: not built; the decision is a closed enum, matched
  exhaustively, and a test will refuse a value outside it.
- D7: not checked by code: a note is free text, so no test can tell that it
  left an acceptance criterion out; the charter carries the rule.
- D8: not checked by code: not built; runner tests with a fake coordinator
  for each form of evidence.
- D10: not checked by code: not built; a test will pin that a comment by an
  untrusted author is not read as an answer.
- D15: not checked by code: not built; a test will pin that a standing rule
  cannot name D4, D5 or D8.
- D19: not checked by code: not built; a pinned test that a run with the
  coordinator off behaves as today.
