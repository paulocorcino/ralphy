# Spike: wake an idle Claude, and the CLI against MCP (2027-01-02)

Questions for [ADR-0076](../adr/0076-agents-in-a-fence-form-a-squad.md) D27:
which door wakes an idle, interactive Claude without harm, and should an agent
use the squad by a CLI or by MCP?

**Setup.** Claude Code 2.1.358 on Windows, interactive sessions in a PTY, in a
throwaway folder, with the user settings off. A false squad server held the
messages, the requests and the alert rules of D5, and served the CLI and MCP from
one function. The facts come from its log, the hooks, the screen and the
transcripts, not from what an agent said. Each case ran three times.

## The doors (model: Haiku)

| Case | `asyncRewake` hook | Channel | Typed line |
| --- | --- | --- | --- |
| Idle | 3 of 3 | 3 of 3 | 3 of 3 |
| Two messages, one second apart | 3 of 3, one turn | 3 of 3, one turn | 3 of 3, one turn |
| In a turn | 3 of 3, after the turn | **0 of 3**, see below | 3 of 3, after the turn |
| A draft in the input line | 3 of 3, draft kept | 3 of 3, draft kept | **0 of 3**, draft sent |
| A permission question is open | 3 of 3, question kept | **0 of 3**, alert ignored | 3 of 3, question kept |
| A task in the background | 3 of 3 | 3 of 3 | 3 of 3 |
| After `/compact` | 3 of 3 | 3 of 3 | 3 of 3 |
| After `/clear` | 3 of 3 | 3 of 3 | 3 of 3 |
| After 15 minutes idle | 3 of 3 | 3 of 3 | 3 of 3 |

- **The `asyncRewake` hook passed each case.** A hook on `SessionStart` and on
  `Stop` waits for the server and ends with code 2. The agent read its message 2 to
  4 s after the alert. It sees the text as "Stop hook blocking error".
- **The two columns "in a turn" are not the same test.** For the hook and the typed
  line, the server held the alert until the turn ended. The channel got it at once,
  to see its own queue: Claude took the alert into the open turn and did not
  act on it. With the rule of D5 the channel would not get it then.
- At the open permission, all three got the alert at once, against D5. Nothing
  was approved. The typed line went to the message queue of this version
  ("You can answer in a moment"), which is not a documented promise.
- **A channel of our own needs `--dangerously-load-development-channels`.**
- **A `Stop` hook with `block`** gave the alert at the end of a turn, 3 of 3, and never
  woke an idle agent, 0 of 3.

## The dialogs (model: Sonnet, `asyncRewake`, two agents)

1. A question and its answer.
2. Work with a "starting" note, then `finished`.
3. Two open questions to one member.
4. Work that fails.
5. A request taken back.
6. The operator writes to a member in the middle of its work.

| For one pair, dialogs 1 to 5 | CLI | MCP |
| --- | --- | --- |
| Dialogs that passed, 1 to 6, all pairs | 18 of 18 | 18 of 18 |
| Seconds | 107 | 110 |
| Turns | 14 | 14 |
| Model calls | 44 | 48 |
| Tokens read from the cache | 1.57 million | 1.75 million |
| Output tokens | 5,543 | 6,006 |
| Calls that the server refused | 0.7 | 0.7 |
| Empty reads | 0 | 0 |

- **Each agent that asked ended its turn and was woken by the answer.** None
  checked again in a loop.
- A "starting" note never closed a request for a result, and each answer closed
  the right one of two questions.
- **The CLI adds permission questions.** An agent joins `squad post` to other
  shell commands in one line, and the allow rule then does not match.
  In all six dialogs of the three pairs there were 14 questions, 7 of them with
  such a line; by MCP there were 7, none for the squad.
- With three pairs each, the small differences in time and tokens prove nothing.
  Dialog 6 by MCP ran in new sessions, because the driver failed there first.

## What the rules of D5 to D24 do not cover yet

- **A correction after `finished` reaches nobody.** In 5 of 6 runs of dialog 6, the
  member finished with the old value, then read the operator's message and fixed it.
  Its correction closed no request, so the lead was not woken. In 2 of 6 it
  did not name the lead.
- **A withdraw can come too late.** In 5 of 6 runs the work was done when the member
  read it. In 3 the member then removed its file, in 2 it kept it.
- **A withdraw is not in the list of D5 that starts a turn.** The false server did
  start one.
- An agent marked its answer to a plain operator message as `finished`; the
  server refused it (3 of 3 in the trial runs, with no charter on the intents).

In the real task below the false server already had the two rules that answer the
first and third point: a correction and a withdraw start a turn. No run needed them.

## A real task (model: Sonnet, three runs for each side)

A small Python billing package broke most of 15 written rules. The operator's text
gave only the goal: make the code follow the rules, with tests. 24 hidden checks gave
the score: 4 of 24 before the work, 24 of 24 for a reference solution.

- **Squad:** a lead, a builder and a reviewer, three sessions, by the CLI.
- **Control:** one Claude as the lead, told to use its own sub-agents, one that
  builds and one that reviews.

| Mean of three runs | Squad | Own sub-agents |
| --- | --- | --- |
| Hidden checks | 24 of 24, each run | 24 of 24, each run |
| Seconds | 206 (182 to 227) | 345 (319 to 391) |
| Tokens, weighted by price | 310,000 | 378,000 |
| Output tokens | 22,700 | 37,000 |
| Permission questions, all runs | 7 | 14 |
| Messages of the operator after the goal | 0 | 0 |

The weights are 1 for input, 1.25 for a cache write, 0.1 for a cache read and 5
for output.

- **The task does not separate the two on quality:** both reached the top score.
- The squad was faster in each run. Three runs, one task and a different number of
  commands in each run do not prove that it always is.
- **There was no conversation.** In each run the lead gave the work to the builder,
  then to the reviewer, and reported. Nobody asked a question or objected, and the
  builder and the reviewer never wrote to each other, although they could. In one run
  the lead sent two findings of the reviewer back to the builder.
- The lead and the reviewer changed no file with an edit tool, by the charter alone.
- No request stayed open, no squad stopped, and no permission question came from
  the `squad` command.

So the squad carries delegation between separate consoles at no extra cost here.
What a *talk* between agents adds is still not shown: the rules were complete and one
agent could do all of the work.

## A task that needs a talk (model: Sonnet)

Two agents each own one half of a small program (`api/`, `client/`), and each knows
four or five facts that are written nowhere. Some facts of one side change the code of the
other. Two rules were known only to the operator. In the middle of the work the operator
added a requirement. A script played the operator, with the same texts for both sides. 20
hidden checks gave the score: 0 before, 20 for a reference solution.

- **Squad:** a lead and the two owners, three sessions, by the CLI.
- **Control:** one Claude as the lead, with the two owners as its own sub-agents, which
  had the same texts and the same facts.

| Run | Hidden checks | Seconds | Tokens, weighted | Messages |
| --- | --- | --- | --- | --- |
| Squad 1 | 20 of 20 | 121 | 352,000 | 15 |
| Squad 2 | 20 of 20 | 183 | 518,000 | 28 |
| Squad 3, not valid | 17 of 20, stopped | 111 | 282,000 | 13 |
| Squad 4 | 20 of 20 | 255 | 666,000 | 43 |
| Control 1 | 20 of 20 | 167 | 447,000 | |
| Control 2 | 20 of 20 | 183 | 337,000 | |
| Control 3, not valid | 0 of 20, not started | 52 | 134,000 | |
| Control 4 | 20 of 20 | 134 | 333,000 | |

Squad 3 and control 3 are errors of the test tools, and run 4 of each side replaces
them. In squad 3 the false server did not alert a member that got a plain message
in the middle of a turn, which D5 asks for. In control 3 the script did not see
the questions of the lead.

- **The agents did talk.** In each squad run the two owners told their facts, and the
  facts reached the other side before the code was written. In runs 2 and 4 the owners also
  wrote to each other, proposed fields, objected and agreed.
- **The squad was not better.** In the valid runs the score is the same. The squad used
  38% more tokens (512,000 against 372,000 on average) and 15% more time (186 s against 161 s).
  The sub-agents gave their facts to the lead, and the lead carried them.
- **The rule "a plain mention never starts a turn" stopped the work.** In squad 4 the false
  server followed D5. The lead sent its ruling to an idle owner as `inform`, twice. The
  owner was not woken, and nothing moved until the operator asked. In the words of the
  lead: "my last rulings reached nina without restarting their work".
- **All four squad leads asked the operator in their own terminal.** One also asked in
  the chat, after the operator wrote that nothing moved. The charter of the test said only
  "in plain text". In the product the squad panel would not show such a question.
- **The time and the tokens are not a clean comparison.** The script read a question in
  the terminal only when every agent was idle. In squad 4 the lead asked after 55 s
  and got its answer after 144 s; control 1 and 4 got theirs in about a minute. A part of
  the extra turns of the squad comes from this.

With three valid runs for each side, this shows no advantage of the squad on one task; it does not
prove that there is none on another.

## A tech lead with fixed duties, and three vendors

The same small program, with the rules in `docs/rules.md` and a fixed flow: the lead asks the
operator, gives a work order to the builder, gives the review to the reviewer, sends the
defects back, checks and reports. Only the lead talks to the operator and to the members. The
lead changes no file, and the reviewer changes no file of the repository.

- **Mixed squad:** Claude Code (Sonnet) leads, Codex 0.179.0 (`gpt-6.3-astra`, medium)
  builds, `agy` 1.6.7 (Gemini Helium, medium) reviews. Three consoles, by the CLI.
- **Control:** one Claude (Sonnet) leads, with a builder and a reviewer as its own
  sub-agents, with the same duties.

| Run | Hidden checks | Seconds | Claude tokens, weighted |
| --- | --- | --- | --- |
| Mixed 5 | 20 of 20 | 325 | 151,000 |
| Mixed 6 | 20 of 20 | 387 | 188,000 |
| Control 5 | 20 of 20 | 204 | 298,000 |
| Control 6 | 20 of 20 | 244 | 366,000 |

Runs 1 to 4 tested the script and are not in the table. They ended early for these
reasons: an error of the script, low memory on the machine, and a question on the screen of a
member. Control 2 also gave 20 of 20, in 243 s, with a shorter text from the operator.

- **The flow held.** In both mixed runs each member kept its duty, every question to
  the operator came in the chat, and the operator had to push nothing. The change in the
  middle went out as a new work order (*expects a result*), and it was not lost.
- **The mixed squad used half of the Claude tokens and 59% more time.** The tokens of Codex
  and `agy` were not counted, so this is work moved to other accounts, not a saving.
- **The result was the same.** All 20 checks passed before the review in both mixed runs. In
  mixed 6 the reviewer then found a real fault that no check had: a row with `currency` set
  to `None` next to a USD row stops the report. The builder fixed it. Of the three
  controls, one has the same fault and two refuse the value with a clear error.
- **A reviewer of another vendor saw no more.** In a separate test each vendor reviewed the same
  code with 8 planted defects, three times, alone and with no console. All nine reviews
  found all 8. Codex also reported, each time, an amount above 2^53 cents.

### How each vendor wakes and where it stops

- **Codex:** `codex queue --thread <id> --message <text>` started a turn in an idle
  console, with no app server running. The thread id is known only after the first turn, so the
  first alert is typed. Enter is a separate write, 1.5 s after the text; after 0.4 s it was
  not taken.
- **`agy`:** the typed line woke it. In the `accept-edits` mode it asked before each
  `squad` command, although `--settings` had an allow rule. In the `auto` mode it asked only for
  some long messages.
- **A screen that asks for trust in the folder swallows the alert.** In a new folder Codex showed
  such a screen. The server sent the alert, nothing started, and no error came. An alert is
  delivered only when a turn starts. `-c projects={'<path>'={trust_level="trusted"}}` gives
  the trust for one session and leaves the user's config as it was.

## Grok Build, another lead, and `whoami` after a lost session

**The same flow with other members,** two runs for each row, with the same task and texts as above.
Every run gave 20 of 20, with no push from the operator and no file changed by the lead.

| Lead | Builder | Reviewer | Seconds |
| --- | --- | --- | --- |
| Claude | Codex | `agy` | 325 and 387 |
| Claude | Grok Build 2.0.31 (`grok-4.7`) | Codex | 311 and 305 |
| Codex | Claude | `agy` | 387 and 272 |
| One Claude with its own sub-agents | | | 204 and 244 |

So the duty of lead is not tied to Claude. Grok Build and `agy` were not tested as the lead. In both
runs with Grok Build the reviewer found that amounts above 2^53 lose digits in the phone app; the
builder fixed it and the reviewer confirmed it. All the tests with Grok Build used 1.2% of a weekly
Premium limit, with no paid use.

**`whoami`.** A console started with no name and no duty in its charter, only "run `squad whoami`
first". It had to answer with a code word that only `whoami` gives. Then the session was ended in the
middle of a work order, and a new session had to find its role and finish the work.
Three runs for each vendor, in seconds:

| Vendor | Door | Answers when idle | Second message, sent in a turn | Finds its role and finishes after the loss |
| --- | --- | --- | --- | --- |
| Claude | `asyncRewake` hook | 3 of 3, 7 to 8 | 3 of 3 | 3 of 3, 31 to 35 |
| Codex | typed first, then `codex queue` | 3 of 3, 17 | 3 of 3 | 3 of 3, 46 to 53 |
| Grok Build | typed line | 3 of 3, 7 to 10 | 3 of 3 | 3 of 3, 30 to 44 |
| `agy` | typed line | 3 of 3, 73 to 88 | 3 of 3 | 3 of 3, 107 to 122 |

- `agy` is slow because each shell command takes 10 to 20 s to start in its console.
- The first three runs of Codex and `agy` were not valid. For `agy` the time limit of the test was too short. For
  Codex the test sent the alert to the id of the ended session: `codex queue` said that it
  queued the message, and nobody got it.
- Grok Build runs an `asyncRewake` hook and does not wake by it (one run). The alert was lost with no error.

## Not measured

- Consoles that live for days, and an operator who reads the chat and writes to any member.
- A large task, where one context is not enough; the tokens of Codex, `agy` and Grok Build.
- A member on another machine.
- Linux and macOS; a compaction in the middle of a turn; a restart of the daemon while a
  hook waits; more than 15 minutes idle.
