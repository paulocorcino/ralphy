/* ---------------------------------------------------------------------------
   ralphy workbench shell — the spawn channel and the run verbs

   A verb that streams (a Spawn call) runs on a `spawn` channel of the page's
   one socket: `createSpawn` gives the call. `wireRunVerbs` turns each
   daemon-bound `workbench:action` (`ACTION_TO_VERB`) into such a call, and
   raw `status:"output"` chunks feed the Runs panel live (ADR-0032 §5,
   ADR-0036). `wb-daemon.ts` builds both.
--------------------------------------------------------------------------- */
import { WBFail } from "./wb-fail.ts";
import { socketFrame } from "./wb-api.ts";
import { WBRun } from "./wb-runs.ts";
import { sendWindow } from "./wb-events.ts";
import { CONNECT_TIMEOUT_MS } from "./wb-resume.ts";
import type { PageChannels } from "./wb-channels.ts";
import type { PageSocket } from "./wb-daemon-subscriptions.ts";
import type { Messages } from "./wb-messages.ts";

/** What `wb-daemon.ts` gives the spawn call. */
export type SpawnDeps = {
  page: PageSocket;
  /** The next command id of the door, shared with its one-reply commands. */
  takeId: () => number;
  /** The tag byte of a `[tag][JSON]` command frame. */
  tagCommand: number;
};

// Which `workbench:action`s reach the daemon, and as which verb. The generic
// `command` action carries its verb in the event detail (triage/push).
export const ACTION_TO_VERB: Partial<Record<WorkbenchActionName, string>> = { "run-start": "run" };

export function createSpawn({ page, takeId, tagCommand }: SpawnDeps) {
  // Fire the verb on a `spawn` channel of the page socket and stream each
  // reply's `payload` (which carries `status`) to `onStatus`. The channel ends
  // on the terminal `exited`/`error`, or when the daemon or the socket ends
  // it: then `onStatus` hears `error`. A socket that ends mid-run ends the
  // command: the next socket does not run the verb again. A page socket that
  // does not open within the handshake deadline runs nothing.
  return function spawn(
    verb: string,
    payload: CommandPayload,
    onStatus: (st: SpawnStatus) => void,
  ) {
    const id = takeId();
    let over = false;
    let left = false;
    let leave: (() => void) | null = null;
    const finish = () => {
      over = true;
      left = true;
      clearTimeout(deadline);
      leave?.();
    };
    const lost = () => {
      if (!left) onStatus({ status: "error", message: "The connection closed early." });
      finish();
    };
    const deadline = setTimeout(lost, CONNECT_TIMEOUT_MS);
    leave = page.join({
      onOpen: (channels: PageChannels) => {
        if (over) return;
        clearTimeout(deadline);
        const ch = channels.open("spawn", { command: { id, verb, payload } });
        ch.onFrame = (inner: Uint8Array) => {
          if (over || inner[0] !== tagCommand) return;
          let status: SpawnStatus;
          try {
            status = socketFrame<{ payload: SpawnStatus }>(inner).payload;
          } catch {
            return;
          }
          onStatus(status);
          if (status.status === "exited" || status.status === "error") finish();
        };
        ch.onClosed = lost;
      },
    });
    // oxlint-disable-next-line typescript/no-unnecessary-condition -- the callbacks above set both
    if (over && !left) finish();
    return id;
  };
}

/** The spawn call `createSpawn` gives. */
export type Spawn = ReturnType<typeof createSpawn>;

// Turn a daemon-bound `workbench:action` into a Spawn call. `project`→`repo`
// (the handler reads `payload.repo`); run params ride the payload as closed-enum
// values the daemon validates.
export function wireRunVerbs(window: Window, document: Document, messages: Messages, spawn: Spawn) {
  document.addEventListener("workbench:action", (e) => {
    // A `workbench:action` always carries its `action`; a bare event names none.
    const d = e.detail;
    // oxlint-disable-next-line typescript/no-unnecessary-condition -- a bare event has no detail
    if (d === null || d === undefined) return;
    const verb = ACTION_TO_VERB[d.action] ?? (d.action === "command" ? d.verb : null);
    if (verb === null || verb === "") return;
    const payload =
      d.action === "run-start"
        ? { repo: d.project, agent: d.agent, planAgent: d.planAgent, branchMode: d.branchMode }
        : { repo: "project" in d ? d.project : undefined };
    // The CLI refuses by EXITING NON-ZERO after streaming its complaint to
    // stdout — `WBFail.isError` never fires for that shape, which is why a
    // refusal used to live only in the raw feed (#331). Both terminal paths
    // (non-zero `exited`, and an `error` frame) raise the sticky panel line;
    // no other frame does, so a socket that dies mid-stream leaves the last
    // state rather than a false success.
    // `pending` is load-bearing: the chunks are raw bytes, NOT lines — a
    // refusal measured live arrived split mid-sentence, so a per-chunk "last
    // line" reports a fragment. Lines are finalized on the newline that ends
    // them, and the trailing partial (a CLI that does not end with one) on the
    // terminal frame.
    // A lone `\r` is a line break here too: a CLI rendering a progress bar
    // emits nothing else, and `pending` must not grow for the run's lifetime —
    // an unbounded buffer feeding an unbounded banner is the very deformation
    // this issue removes, so it is capped like the raw feed is.
    const PENDING_CAP = 4096;
    let lastLine = "";
    let pending = "";
    const feedLines = (text: string) => {
      pending += text;
      const parts = pending.split(/\r\n|\n|\r/u);
      pending = parts.pop() ?? "";
      if (pending.length > PENDING_CAP) pending = pending.slice(-PENDING_CAP);
      for (const line of parts) if (line.trim() !== "") lastLine = line.trim();
    };
    const finalLine = () => {
      if (pending.trim() !== "") lastLine = pending.trim();
      pending = "";
      return lastLine;
    };
    spawn(verb, payload, (s: SpawnStatus) => {
      if (s.status === "output") {
        const chunk = s.chunk || "";
        window.WBRuns.output(chunk);
        feedLines(chunk);
      } else if (WBFail.isError(s)) {
        const msg = WBFail.failed(s, "Could not start: the daemon gave no reason.");
        messages.flash(msg);
        sendWindow(window, "workbench:run-verb-failed", { message: msg });
      } else if (s.status === "exited") {
        sendWindow(window, "workbench:run-verb-failed", {
          message: WBRun.exitNote(verb, s.code, finalLine()),
        });
      }
    });
  });
}
