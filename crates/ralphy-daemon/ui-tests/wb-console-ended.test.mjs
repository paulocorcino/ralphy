// Unit tests for what a console says when it ended (wb-console-ended.ts) and
// the model and tool a console row shows. No socket and no DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readSocketEvent } from "../assets/ui/wb-console-frames.ts";
import { endNotice, TAG_COMMAND } from "../assets/ui/wb-console-session.ts";
import { restsAtEnd } from "../assets/ui/wb-console-ended.ts";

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

test("only a recorded agent console that ended by itself becomes inactive", () => {
  const agent = { _deskKind: "agent", _deskRepo: "owner/r", _deskUnrecorded: false, _ending: false };
  assert.equal(restsAtEnd(agent, "child-exited"), true);
  const peer = { ...agent, _deskRepo: "01ARZ3NDEKTSV4RRFFQ69G5FAV/owner/r" };
  assert.equal(restsAtEnd(peer, "child-exited"), true, "a peer's console too");
  const stays = [
    [agent, "taken-over"],
    [agent, null],
    [{ ...agent, _ending: true }, "child-exited"],
    [{ ...agent, _deskKind: "console" }, "child-exited"],
    [{ ...agent, _deskUnrecorded: true }, "child-exited"],
  ];
  for (const [win, announced] of stays) {
    assert.equal(restsAtEnd(win, announced), false, JSON.stringify([win, announced]));
  }
});
