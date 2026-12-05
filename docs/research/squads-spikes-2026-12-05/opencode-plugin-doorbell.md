# OpenCode 2.x: can the plugin ring the doorbell? (ADR-0076 D5)

Date: 2026-12-05. Windows 11. OpenCode 2.3.2 (`@opencode/cli`, `opencode --version`).
The TUI ran in a `pywinpty` PTY (140x40) in a scratch git repo. The plugin came
only from `OPENCODE_CONFIG_CONTENT={"plugin":["file:///<folder>"],"model":...}`.
Each claim is marked measured or inferred.

## Verdict

- **Yes, with `--standalone`.** The plugin calls
  `ctx.session.prompt({ sessionID, text, delivery })`. On an idle TUI session this
  starts a new turn at once. The TUI shows the doorbell as a user message, and the
  agent answers it. (measured)
- **No, in the default mode.** A plain `opencode` TUI joins the operator's shared
  service (`opencode serve --service`). The service never loaded the plugin from the
  TUI's `OPENCODE_CONFIG_CONTENT`. The plugin wrote no line at all. The service log
  shows that it loaded only the operator's global plugin for the scratch folder.
  (measured)

## The API

- `ctx.session` keys on 2.3.2: `hook`, `list`, `create`, `get`, `remove`,
  `switchAgent`, `switchModel`, `prompt`, `generate`, `command`, `compact`,
  `synthetic`, `interrupt`, `update`, `move`, `wait`, `context`, `instructions`.
  (measured)
- The plugin context has no TUI API (no `appendPrompt` or `submitPrompt`). Plugins
  run in the server, per opencode.ai/v2/docs/build/plugins/server. (measured, docs)
- `prompt` returns the inbox item at once:
  `{"id":"msg_…","sessionID":"ses_…","type":"user","payload":{"text":"You have 1
  letter. Read it with inbox_read."},"delivery":"steer"}`. (measured)
- `prompt` with no `sessionID` fails: `SchemaError(Missing key at ["sessionID"])`.
  The plugin gets the id from the `session.created` event, which the TUI's session
  raises. (measured)
- `synthetic` was not tried.

## Idle, and busy

| Case | Event order | Result |
| --- | --- | --- |
| idle, `delivery: "steer"` | `inbox.enqueued`, `inbox.delivered` within 25 ms, `step.started` 2 s later | a new turn starts, and the agent answers (measured) |
| busy (`sleep 20` running), `"steer"` (the default) | `enqueued` at once; `delivered` 15 s later, when the shell tool ended (`step.ended`) | the running tool is not stopped; the doorbell enters the **same turn** at the next step boundary (measured) |
| busy, `"queue"` | `enqueued` at once; `delivered` after the turn's last step (the "done" reply) | it waits for the turn to end, then starts a new turn (measured) |

D5 says that a doorbell for a `working` receiver waits for the turn end. So Ralphy
must pass `delivery: "queue"`. (inferred)

## Processes

- With `--standalone`, the TUI (PID 10212) starts its own child
  `opencode serve --stdio --port 0`, which starts `opencode-pty.exe daemon`. The
  plugin runs in that child (its `ppid` is the TUI), and the TUI's env reaches it.
  This server has no TCP port. Ralphy does not start it: the TUI does. (measured)
- After a tree kill of the TUI PID, no process of that tree was left. (measured)

## Limits

1. **Default mode loses the plugin.** This is also true for the state plugin
   (ADR-0085): with the shared service, a 2.x console gets no agent state. (inferred
   from the same mechanism, not tested with that plugin)
2. **`--standalone` changes the console.** The session lives in the TUI's private
   server, so other clients of the service do not see it. The shell was Git Bash,
   not `pwsh`. (measured: Git Bash; the rest inferred)
   Follow-up (#1163, measured): the shell follows the `SHELL` variable of the
   TUI's env. The spike started the TUI from Git Bash, which sets `SHELL`; with
   no `SHELL`, the same TUI ran `pwsh.EXE`. A console gets the daemon's env, as
   the shared service got the env it started with.
3. **The 2.x TUI raises no `session.execution.*` events.** A turn showed only
   `session.inbox.*`, `session.step.*` and `session.tool.*`. The state plugin ends a
   turn only on `session.execution.*`, so it would never write `session.idle` for a
   TUI console. (measured for the events; the consequence is inferred)
   Follow-up (#1163, measured with `--standalone`, a plain turn and a turn with a
   permission): the TUI raises `session.execution.started` before the first
   step and `session.execution.succeeded` after the last `session.step.ended`
   (`finish: "stop"`), and `permission.asked` / `permission.replied`. So the
   state plugin needs no change. The spike's recording above saw none, likely
   because it did not cover the whole turn.
4. The plugin needs a way to hear the daemon. This spike polled a trigger file
   once per second. (measured)
5. `anthropic/claude-haiku-5-5` failed with `invalid x-api-key` (the stored key).
   The spike used `opencode/hy4-flash-free` (cost 0). The shared-service run left
   one failed session in the operator's store. (measured)
6. Not tested: an operator draft in the input line while the doorbell arrives.

## Minimal plugin

```js
export default {
  id: "doorbell",
  async setup(ctx) {
    let lead;
    const ac = new AbortController();
    (async () => {
      for await (const e of ctx.event.subscribe({ signal: ac.signal })) {
        if (e.type === "session.created" && !e.data.parentID) lead ??= e.data.sessionID;
      }
    })().catch(() => {});
    const ring = () => ctx.session.prompt({
      sessionID: lead,
      text: "You have 1 letter. Read it with inbox_read.",
      delivery: "queue",
    });
    // call ring() when the daemon signals (the spike polled a trigger file)
    return () => ac.abort();
  },
};
```
