// Unit tests for what a console says when it ended (wb-console-ended.ts) and
// the model and tool a console row shows. No socket and no DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readSocketEvent } from "../assets/ui/wb-console-frames.ts";
import { endNotice, TAG_COMMAND } from "../assets/ui/wb-console-session.ts";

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
