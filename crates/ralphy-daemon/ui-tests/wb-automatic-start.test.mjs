// Unit tests for Settings → Sleep and start → Start running agents again (wb-automatic-start.ts),
// over the shared replies `consoles.automatic-start` and `consoles.automatic-start.status`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, openSetting } from "./harness.mjs";

test("the automatic start shows the daemon's setting, and puts a refused change back", async (t) => {
  const refused = { status: "error", message: "it could not be saved." };
  const replies = [fixture("consoles.automatic-start.status"), refused, fixture("consoles.automatic-start")];
  const { s, sent } = await openSetting(t, "wbAutomaticStart", ...replies);
  assert.deepEqual([s.loaded, s.on], [true, true]);
  const box = { checked: false };
  await s.turn(box);
  assert.deepEqual(
    [box.checked, s.note],
    [true, "Could not change the automatic start: it could not be saved."],
  );
  box.checked = false;
  await s.turn(box);
  assert.deepEqual([box.checked, s.on, s.note], [false, false, ""]);
  assert.deepEqual(sent.at(-1), ["consoles.automatic-start", { on: false }]);
});
