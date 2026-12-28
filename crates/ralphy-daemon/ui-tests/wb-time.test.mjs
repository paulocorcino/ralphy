// Unit tests for assets/ui/wb-time.ts: an instant shown as a local time. The
// dates are built from local parts, so no test depends on the zone it runs in.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inLocale } from "./browser-locale.mjs";
import {
  axisTimes,
  calendarDay,
  calendarDayShort,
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

test("a value that is no instant gives no text", () => {
  const forms = [calendarDay, clockTime, dayText, exactTime, fullTime, momentTime, nextTime];
  for (const text of forms) {
    assert.equal(text("not a time"), "");
    assert.equal(text(Number.NaN), "");
  }
});

test("a time of day has two digits for the minutes, and midnight is 00 in 24 hours", () => {
  assert.equal(clockTime(NOW), "14:02");
  assert.equal(clockTime(new Date(NOW).toISOString()), "14:02");
  assert.equal(clockTime(at(2026, 0, 5, 0, 5)), "00:05");
});

test("a chart with a short span shows each time once", () => {
  const start = at(2026, 0, 5, 15, 44, 0);
  const half = [0, 500, 1000, 1500, 2000].map((after) => start + after);
  assert.deepEqual(axisTimes(half, 500), ["15:44:00", "", "15:44:01", "", "15:44:02"]);
});

test("a moment leaves out the parts that are the same as now", () => {
  assert.equal(momentTime(at(2026, 0, 5, 0, 0), NOW), "00:00");
  assert.equal(momentTime(at(2026, 0, 4, 23, 59), NOW), "04/01, 23:59");
  assert.equal(momentTime(at(2025, 11, 31, 9, 2), NOW), "31/12/2025, 09:02");
});

test("a time to wait for has a weekday only while it names one day", () => {
  assert.equal(nextTime(at(2026, 0, 5, 20, 0), NOW), "20:00");
  assert.equal(nextTime(at(2026, 0, 6, 9, 0), NOW), "Tue 09:00");
  assert.equal(nextTime(at(2026, 0, 12, 9, 0), NOW), "12/01, 09:00");
  // A reset that passed is no wait.
  assert.equal(nextTime(at(2026, 0, 4, 9, 0), NOW), "04/01, 09:00");
});

test("a full time is always complete, in the zone it is given", () => {
  const instant = "2026-10-15T19:48:00Z";
  assert.equal(fullTime(instant, "UTC"), "15/10/2026, 19:48");
  assert.equal(fullTime(instant, "America/Sao_Paulo"), "15/10/2026, 16:48");
});

test("an exact time has the seconds", () => {
  assert.equal(exactTime(NOW), "05/01/2026, 14:02:47");
});

test("a day has no time of day", () => {
  assert.equal(dayText(NOW), "05/01/2026");
});

test("a date with no time is the same day in each zone", () => {
  const zone = process.env.TZ;
  try {
    for (const tz of ["Pacific/Honolulu", "Pacific/Auckland"]) {
      process.env.TZ = tz;
      assert.equal(calendarDay("2026-12-06"), "06/12/2026");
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

// `Intl` puts a narrow no-break space before AM and PM.
const spaced = (text) => text.replaceAll("\u202F", " ");

// The instants are made here: a test before this one can leave another zone.
const forms = () => {
  const now = at(2026, 0, 5, 14, 2, 47);
  return [
    clockTime(at(2026, 0, 5, 9, 2)),
    fullTime(now),
    exactTime(now),
    dayText(now),
    calendarDay("2026-12-06"),
    calendarDayShort("2026-12-06"),
    momentTime(at(2026, 0, 4, 23, 59), now),
    nextTime(at(2026, 0, 6, 9, 0), now),
  ];
};
const shown = (locale) => inLocale(locale, forms).map((text) => spaced(text));

test("each form is in the format of the browser's language, with the weekday in English", () => {
  assert.deepEqual(shown("pt-BR"), [
    "09:02",
    "05/01/2026, 14:02",
    "05/01/2026, 14:02:47",
    "05/01/2026",
    "06/12/2026",
    "06/12",
    "04/01, 23:59",
    "Tue 09:00",
  ]);
  assert.deepEqual(shown("en-US"), [
    "9:02 AM",
    "1/5/2026, 2:02 PM",
    "1/5/2026, 2:02:47 PM",
    "1/5/2026",
    "12/6/2026",
    "12/6",
    "1/4, 11:59 PM",
    "Tue 9:00 AM",
  ]);
});

test("the ticks of an axis have seconds only when they differ by them, and midnight shows its day", () => {
  const afternoon = at(2026, 0, 5, 14, 2, 47);
  assert.deepEqual(axisTimes([afternoon], 5000), ["14:02:47"]);
  assert.deepEqual(axisTimes([afternoon], 60_000), ["14:02"]);
  assert.deepEqual(axisTimes([at(2026, 0, 4, 18, 0), at(2026, 0, 5, 0, 0)], 21_600_000), [
    "18:00",
    "05/01",
  ]);
});
