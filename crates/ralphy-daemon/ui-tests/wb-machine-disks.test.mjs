// Unit tests for the disks of the load summary (assets/ui/wb-machine-load.ts):
// which disks show, and the button for the others. The store's binding of the
// rows is in wb-resources-performance.test.mjs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { moreDisksText, summaryRows } from "../assets/ui/wb-machine-load.ts";

const GIB = 1024 ** 3;
const ENTRY = fixture("machine-meter").daemons[0];

// A disk of 100 GB with `used` GB used.
const disk = (mount, used) => ({ mount, total: 100 * GIB, free: (100 - used) * GIB, unknown: {} });
const frameOf = (volumes) => ({ ...fixture("machine-detail"), view: "summary", volumes });
const FIVE = frameOf([disk("C:", 50), disk("D:", 10), disk("E:", 90), disk("F:", 20), disk("G:", 70)]);

const disksOf = (frame, all) =>
  summaryRows(ENTRY, frame, all)
    .filter((r) => r.key.startsWith("disk"))
    .map((r) => [r.label, r.value]);

test("up to three disks all show, and no button", () => {
  const frame = frameOf([disk("C:", 50), disk("D:", 67), disk("E:", 10)]);
  assert.deepEqual(disksOf(frame, false), [["Disk C:", "50 %"], ["Disk D:", "67 %"], ["Disk E:", "10 %"]]);
  assert.equal(moreDisksText(frame, false), "");
});

test("a disk whose space is not known shows a dash and the reason", () => {
  const lost = { mount: "D:", total: null, free: null, unknown: { total: "failed", free: "failed" } };
  const row = summaryRows(ENTRY, frameOf([disk("C:", 50), lost]), false).at(-1);
  assert.deepEqual([row.label, row.value, row.title], ["Disk D:", "—", "The read failed"]);
});

test("the button of the summary shows every disk, then the fullest again", () => {
  const { state } = loadShell();
  const machine = state.$store.machine;
  const g = { key: "local", environment: "Windows 11" };
  machine.entries = { local: { ...ENTRY, daemon: "local", state: "live" } };
  machine.summaries = { local: FIVE };
  const scope = { $store: state.$store, g };
  const button = partMarkup("wb-machine-summary.part.html").match(/<button[^>]*machine-summary-more[^>]*>/u)[0];
  const text = button.match(/x-text="([^"]*)"/u)[1];
  const click = button.match(/@click="([^"]*)"/u)[1];
  const mounts = () =>
    machine
      .summaryRows(g)
      .filter((r) => r.key.startsWith("disk"))
      .map((r) => r.label.replace("Disk ", ""));

  assert.deepEqual(mounts(), ["C:", "E:", "G:"], "the three fullest, in the order of the daemon");
  assert.equal(valueIn(scope, text), "+2 disks");
  runIn(scope, click);
  assert.deepEqual(mounts(), ["C:", "D:", "E:", "F:", "G:"]);
  assert.equal(valueIn(scope, text), "Fewer disks");
  runIn(scope, click);
  assert.deepEqual(mounts(), ["C:", "E:", "G:"]);
});

const rows = (...volumes) =>
  summaryRows(ENTRY, frameOf(volumes), false)
    .filter((r) => r.key.startsWith("disk"))
    .map((r) => [r.label, r.title]);

test("the disks of a Mac have a short name, and their path in the title", () => {
  const data = disk("/System/Volumes/Data", 21);
  assert.deepEqual(rows(data), [["Disk", "/System/Volumes/Data"]]);
  assert.deepEqual(rows(data, disk("/Volumes/Backup", 5)), [
    ["Startup disk", "/System/Volumes/Data"],
    ["Disk Backup", "/Volumes/Backup"],
  ]);
  assert.deepEqual(rows(disk("/", 40)), [["Disk /", "/"]]);
});
