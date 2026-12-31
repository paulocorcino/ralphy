// Unit tests for the space of each disk in the Performance sub-tab
// (assets/ui/wb-resources-performance.ts, wb-resources-stats.ts): which
// volumes are on a disk, in its row and in its stat row.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";
import { deviceRows, headOf } from "../assets/ui/wb-resources-performance.ts";
import { stats } from "../assets/ui/wb-resources-stats.ts";

const GIB = 1024 ** 3;

// The golden frame with `volumes`, as the tab keeps it.
const readingsOf = (volumes, disks) => {
  const frame = fixture("machine-detail");
  return { frames: [{ ...frame, volumes, disks: disks ?? frame.disks }], history: null };
};
const volume = (mount, free, disks) => ({ mount, total: 512 * GIB, free: free * GIB, disks, unknown: {} });
const spaceCells = (readings, disk) => stats(`disk:${disk}`, readings).slice(3);

test("each disk shows the used and the whole space of its own volumes", () => {
  const readings = readingsOf([volume("C:", 128, ["Disk 0"]), volume("E:", 10, ["Disk 0"]), volume("D:", 90, ["Disk 1"])]);
  const detail = (name) => deviceRows(readings).find((r) => r.key === `disk:${name}`).detail;
  assert.equal(detail("Disk 0"), "25 % busy · C: 384.0 of 512.0 GB, E: 502.0 of 512.0 GB");
  assert.equal(detail("Disk 1"), "— busy · 422.0 of 512.0 GB");
  const cells = spaceCells(readings, "Disk 0").map((s) => [s.label, s.value, s.note]);
  assert.deepEqual(cells, [
    ["Used on C:", "384.0", "Of 512.0 GB, 128.0 GB free"],
    ["Used on E:", "502.0", "Of 512.0 GB, 10.0 GB free"],
  ]);
});

// The title of a disk with these volumes, and the line under it.
const names = (...mounts) => {
  const readings = readingsOf(mounts.map((mount) => volume(mount, 128, ["Disk 0"])));
  const row = deviceRows(readings).find((r) => r.key === "disk:Disk 0");
  const { title, model } = headOf("disk:Disk 0", readings.frames[0]);
  assert.deepEqual([row.label, row.value], [title, model], "the list and the chart agree");
  return [title, model];
};

test("a disk is named by its volumes, then by its own name and model", () => {
  assert.deepEqual(names("/"), ["Disk /", "Disk 0 · Disk model"]);
  assert.deepEqual(names("C:", "E:"), ["Disk C:, E:", "Disk 0 · Disk model"]);
  assert.deepEqual(names("/", "/home", "/srv", "/var"), ["Disk /, /home +2", "Disk 0 · Disk model"]);
  assert.deepEqual(names(), ["Disk 0", "Disk model"]);
});

const [disk] = fixture("machine-detail").disks;
const { size: _, ...olderDisk } = disk;
const cell = (shown) => {
  const readings = readingsOf([], [shown]);
  return { cell: spaceCells(readings, "Disk 0")[0], row: deviceRows(readings).find((r) => r.label === "Disk 0").detail };
};

test("a disk with no volume listed shows its size, and one with no size an unknown space", () => {
  const sized = cell({ ...disk, size: 8 * GIB });
  assert.deepEqual([sized.cell.label, sized.cell.value, sized.cell.note], ["Size", "8.0", "No volume of this disk is known"]);
  assert.equal(sized.row, "25 % busy · 8.0 GB");
  const older = cell(olderDisk);
  assert.deepEqual([older.cell.value, older.cell.why], ["—", "No volume of this disk is known"], "never 0.0 GB");
  assert.equal(older.row, "25 % busy");
});

test("a disk of a Mac shows its path, no busy share, and what it reads and writes", () => {
  const { frames } = readingsOf([volume("/System/Volumes/Data", 128, ["Disk 0"])]);
  const at = (read, write) => ({
    ...frames[0],
    disks: [{ ...disk, busy: null, read, write, unknown: { busy: "not_supported" } }],
  });
  const readings = { frames: [at(30, 20), at(null, 5), at(100, 100)], history: null };
  const row = deviceRows(readings).find((r) => r.key === "disk:Disk 0");
  assert.deepEqual([row.label, row.detail, row.why], ["Disk /System/Volumes/Data", "384.0 of 512.0 GB", ""]);
  assert.deepEqual(row.data[1], [25, null, 100]);
  const busy = stats("disk:Disk 0", readings)[0];
  assert.deepEqual([busy.value, busy.why], ["—", "Not given by this system"], "the detail keeps the reason");
});
