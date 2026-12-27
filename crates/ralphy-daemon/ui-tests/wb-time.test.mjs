// Unit tests for assets/ui/wb-time.ts: an instant shown as a local time. The
// dates are built from local parts, so no test depends on the zone it runs in.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  axisTimes,
  calendarDay,
  clockTime,
  dayText,
  exactTime,
  fileStamp,
  fullTime,
  momentTime,
  nextTime,
  runningTime,
} from "../assets/ui/wb-time.ts";

const at = (...parts) => new Date(...parts).getTime();
// Monday 5 January 2026, 14:02:47.
const NOW = at(2026, 0, 5, 14, 2, 47);
// Three ticks of a chart in seconds, `step` apart.
const ticks = (step) => [0, 1, 2].map((n) => at(2026, 0, 5, 15, 44, 0) / 1000 + n * step);

test("a value that is no instant gives no text", () => {
  const forms = [calendarDay, clockTime, dayText, exactTime, fullTime, momentTime, nextTime];
  for (const text of forms) {
    assert.equal(text("not a time"), "");
    assert.equal(text(Number.NaN), "");
  }
});

test("a time of day has 24 hours, and midnight is 00", () => {
  assert.equal(clockTime(NOW), "14:02");
  assert.equal(clockTime(new Date(NOW).toISOString()), "14:02");
  assert.equal(clockTime(at(2026, 0, 5, 0, 5)), "00:05");
});

test("the ticks of a chart have seconds only when they are under a minute apart", () => {
  assert.deepEqual(axisTimes(ticks(30)), ["15:44:00", "15:44:30", "15:45:00"]);
  assert.deepEqual(axisTimes(ticks(60)), ["15:44", "15:45", "15:46"]);
  assert.deepEqual(axisTimes([]), []);
});

test("a chart with a short span shows each time once", () => {
  assert.deepEqual(axisTimes(ticks(0.25)), ["15:44:00", "", ""]);
  const [start] = ticks(1);
  const half = [0, 0.5, 1, 1.5, 2].map((after) => start + after);
  assert.deepEqual(axisTimes(half), ["15:44:00", "", "15:44:01", "", "15:44:02"]);
});

test("a moment leaves out the parts that are the same as now", () => {
  assert.equal(momentTime(at(2026, 0, 5, 0, 0), NOW), "00:00");
  assert.equal(momentTime(at(2026, 0, 4, 23, 59), NOW), "4 Jan, 23:59");
  assert.equal(momentTime(at(2025, 11, 31, 9, 2), NOW), "31 Dec 2025, 09:02");
});

test("a time to wait for has a weekday only while it names one day", () => {
  assert.equal(nextTime(at(2026, 0, 5, 20, 0), NOW), "20:00");
  assert.equal(nextTime(at(2026, 0, 6, 9, 0), NOW), "Tue 09:00");
  assert.equal(nextTime(at(2026, 0, 12, 9, 0), NOW), "12 Jan, 09:00");
  // A reset that passed is no wait.
  assert.equal(nextTime(at(2026, 0, 4, 9, 0), NOW), "4 Jan, 09:00");
});

test("a full time is always complete, in the zone it is given", () => {
  const instant = "2026-10-15T19:48:00Z";
  assert.equal(fullTime(instant, "UTC"), "15 Oct 2026, 19:48");
  assert.equal(fullTime(instant, "America/Sao_Paulo"), "15 Oct 2026, 16:48");
});

test("an exact time has the seconds", () => {
  assert.equal(exactTime(NOW), "5 Jan 2026, 14:02:47");
});

test("a day has no time of day", () => {
  assert.equal(dayText(NOW), "5 Jan 2026");
});

test("a date with no time is the same day in each zone", () => {
  const zone = process.env.TZ;
  try {
    for (const tz of ["Pacific/Honolulu", "Pacific/Auckland"]) {
      process.env.TZ = tz;
      assert.equal(calendarDay("2026-12-06"), "6 Dec 2026");
    }
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

test("the time in a file name is padded and sorts", () => {
  assert.equal(fileStamp(at(2026, 0, 5, 4, 3)), "2026-01-05-0403");
});

test("runningTime steps down through the units and never renders a negative", () => {
  assert.equal(runningTime(0), "0s");
  assert.equal(runningTime(45), "45s");
  assert.equal(runningTime(60), "1m");
  assert.equal(runningTime(3600), "1h 0m");
  assert.equal(runningTime(3661), "1h 1m");
  assert.equal(runningTime(86400), "1d 0h");
  assert.equal(runningTime(90061), "1d 1h");
  // Two coarse units only: a day-old daemon never shows minutes.
  assert.equal(runningTime(90000 + 59), "1d 1h");
  // NEGATIVE CONTROL: a clock that ran backwards, and a missing reading, must
  // both render as zero rather than as "-1s" or "NaNs".
  assert.equal(runningTime(-5), "0s");
  assert.equal(runningTime(null), "0s");
  assert.equal(runningTime(), "0s");
});
