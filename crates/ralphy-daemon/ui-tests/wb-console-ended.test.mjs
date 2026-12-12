// Unit tests for what a console says when it ended (wb-console-ended.ts) and
// the model and tool a console row shows. No socket and no DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readSocketEvent } from "../assets/ui/wb-console-frames.ts";
import { endNotice, TAG_COMMAND } from "../assets/ui/wb-console-session.ts";
import { partMarkup } from "./harness.mjs";
import { consoleRows } from "../assets/ui/wb-consoles-view-rows.ts";

function endFrame(payload) {
  const body = new TextEncoder().encode(JSON.stringify({ id: 0, verb: "session-end", payload }));
  const out = new Uint8Array(1 + body.length);
  out[0] = TAG_COMMAND;
  out.set(body, 1);
  return out;
}

function noticeOf(payload) {
  const event = readSocketEvent(endFrame(payload));
  assert.equal(event.kind, "end");
  return endNotice(event.reason, event.message, event.ended);
}

test("an ended console shows its exit code", () => {
  const notice = noticeOf({ reason: "child-exited", exit_code: 3, cause: "exited" });
  assert.match(notice, /Ended with exit code 3/u);
});

test("a closed console says it was closed", () => {
  const notice = noticeOf({ reason: "child-exited", cause: "closed" });
  assert.match(notice, /Closed/u);
  assert.doesNotMatch(notice, /exit code/u);
});

test("an end frame with no cause keeps the old notice", () => {
  assert.equal(noticeOf({ reason: "child-exited" }), "[session closed]");
});

test("a console row shows the model and the current tool", () => {
  const windows = [
    { id: "w1", agent: "claude", name: "a", repo: "r", kind: "agent", running: true },
  ];
  const sessions = [
    { id: 1, record: "w1", agent_state: { state: "working", model: "opus-5", tool: "Bash" } },
  ];
  const [row] = consoleRows({ windows, sessions, openRef: "r" });
  assert.match(row.facts, /opus-5/u);
  assert.match(row.facts, /Bash/u);
});

test("the console row markup binds the facts of the row", () => {
  assert.match(partMarkup("wb-consoles-view.part.html"), /x-text="r\.facts"/u);
});
