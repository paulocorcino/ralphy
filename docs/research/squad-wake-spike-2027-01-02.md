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

## Not measured

- Work where each agent knows something that the others need, or where the operator
  changes the goal; Linux and macOS; other vendors; a compaction in the middle of a turn;
  a restart of the daemon while a hook waits; more than 15 minutes idle.
