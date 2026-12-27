// Unit tests for the free space of each disk in the Performance sub-tab
// (assets/ui/wb-resources-performance.ts, wb-resources-stats.ts): which
// volumes are on a disk, in its row and in its stat row.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";
import { deviceRows } from "../assets/ui/wb-resources-performance.ts";
import { stats } from "../assets/ui/wb-resources-stats.ts";

const GIB = 1024 ** 3;

// The golden frame with `volumes`, as the tab keeps it.
const readingsOf = (volumes, disks) => {
  const frame = fixture("machine-detail");
  return { frames: [{ ...frame, volumes, disks: disks ?? frame.disks }], history: null };
};
const volume = (mount, free, disks) => ({ mount, total: 512 * GIB, free: free * GIB, disks, unknown: {} });
const freeCells = (readings, disk) => stats(`disk:${disk}`, readings).filter((s) => s.label.startsWith("Free"));

test("each disk shows the free space of its own volumes", () => {
  const readings = readingsOf([volume("C:", 128, ["Disk 0"]), volume("E:", 10, ["Disk 0"]), volume("D:", 90, ["Disk 1"])]);
  const detail = (name) => deviceRows(readings).find((r) => r.label === name).detail;
  assert.equal(detail("Disk 0"), "25 % busy · C: 128.0 GB, E: 10.0 GB free");
  assert.equal(detail("Disk 1"), "— busy · 90.0 GB free");
  const cells = freeCells(readings, "Disk 0").map((s) => [s.label, s.value, s.note]);
  assert.deepEqual(cells, [
    ["Free on C:", "128.0", "Of 512.0 GB"],
    ["Free on E:", "10.0", "Of 512.0 GB"],
  ]);
});

test("one disk with no volume listed shows its free space as unknown", () => {
  const readings = readingsOf([], fixture("machine-detail").disks.slice(0, 1));
  const [free] = freeCells(readings, "Disk 0");
  assert.deepEqual([free.value, free.why], ["—", "No volume of this disk is known"], "never 0.0 GB");
});
