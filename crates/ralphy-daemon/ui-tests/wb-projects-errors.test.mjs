import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell } from "./harness.mjs";

const failed = (error, goodAt = 0) => ({ value: true, current: false, error, goodAt });
const current = { value: true, current: true, error: "", goodAt: 3000 };

test("project notices combine equal reasons and preserve each read's scope and time", () => {
  const state = loadShell().state.$store.projects;
  window.Alpine.store("connection").fmtClock = (ms) => `time-${ms}`;
  const cases = [
    [null, null, []],
    [current, current, []],
    [failed("offline"), failed("offline"), ["Projects and peers: Could not read: offline"]],
    [failed("offline", 1000), failed("offline", 1000),
      ["Projects and peers: Read at time-1000. Not current: offline"]],
    [failed("offline", 1000), failed("offline", 2000),
      ["Projects and peers: Could not read: offline. Projects: last read at time-1000; peers: last read at time-2000."]],
    [failed("offline"), failed("offline", 2000),
      ["Projects and peers: Could not read: offline. Projects: no successful read yet; peers: last read at time-2000."]],
    [failed("offline", 1000), failed("refused", 2000),
      ["Projects: Read at time-1000. Not current: offline", "Peers: Read at time-2000. Not current: the daemon refused it"]],
    [failed("offline"), current, ["Projects: Could not read: offline"]],
    [current, failed("offline"), ["Peers: Could not read: offline"]],
  ];
  for (const [repos, fleet, expected] of cases) {
    state.reposRead = repos;
    state.fleetRead = fleet;
    assert.deepEqual(state.readNotices(), expected);
    assert.equal(state.reposRead, repos);
    assert.equal(state.fleetRead, fleet);
  }
});
