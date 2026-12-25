// Unit tests for the memory and the CPU numbers under the large chart
// (assets/ui/wb-resources-stats.ts): what each system sends beyond the memory, and
// the highest value of the last hour.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";
import { stats } from "../assets/ui/wb-resources-stats.ts";

const GIB = 1024 ** 3;

test("the memory numbers follow what the system sends", () => {
  const cases = [
    [{ commit: { used: 33 * GIB, limit: 40 * GIB } }, ["Reserved memory", "33.0", ""]],
    [{ swap: { used: GIB, total: 4 * GIB } }, ["Swap", "1.0", ""]],
    [{ unknown: { commit: "timed_out" } }, ["Reserved memory", "—", "The system did not answer in time"]],
    [{ unknown: { swap: "not_allowed" } }, ["Swap", "—", "Not allowed by the system"]],
    [{}, undefined],
  ];
  for (const [change, expected] of cases) {
    const frame = { ...fixture("machine-detail"), commit: null, swap: null, unknown: {}, ...change };
    const [inUse, beyond] = stats("memory", { frames: [frame], history: null });
    assert.equal(inUse.label, "In use");
    const read = beyond === undefined ? undefined : [beyond.label, beyond.value, beyond.why];
    assert.deepEqual(read, expected, JSON.stringify(change));
  }
});

test("the highest value counts the readings after the daemon's hour", () => {
  const frame = fixture("machine-detail");
  const later = { ...frame, at: frame.history.hour.at.at(-1) + 1000, cpu: 91 };
  const [inUse] = stats("cpu", { frames: [later], history: frame.history });
  assert.equal(inUse.note, "Highest in the last hour: 91 %");
});
