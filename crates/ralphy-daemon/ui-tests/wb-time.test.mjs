// Unit tests for assets/ui/wb-time.ts: an instant shown as a local time. The
// dates are built from local parts, so no test depends on the zone it runs in.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  clockTime,
  dateText,
  dateTime,
  localParts,
  longDateTime,
  sameDay,
  weekdayText,
} from "../assets/ui/wb-time.ts";

test("a value that is no instant gives no text", () => {
  for (const text of [clockTime, dateText, dateTime, longDateTime, weekdayText]) {
    assert.equal(text("not a time"), "");
    assert.equal(text(Number.NaN), "");
  }
});

test("a time of day has the hour and the minute, and no seconds", () => {
  const at = new Date(2026, 0, 5, 9, 2, 47);
  for (const instant of [at.getTime(), at.toISOString()]) {
    assert.match(clockTime(instant), /\b0?9\b.*\b02\b/u);
    assert.doesNotMatch(clockTime(instant), /47/u);
  }
});

test("a long time reads as day, month, year and the time of day, in the zone it is given", () => {
  const at = "2026-10-15T19:48:00Z";
  assert.equal(longDateTime(at, "UTC"), "15 Oct 2026, 19:48");
  assert.equal(longDateTime(at, "America/Sao_Paulo"), "15 Oct 2026, 16:48");
});

test("a day begins at midnight of the browser", () => {
  const last = new Date(2026, 0, 5, 23, 59).getTime();
  assert.equal(sameDay(new Date(2026, 0, 5, 0, 0).getTime(), last), true);
  assert.equal(sameDay(last, last + 60000), false);
});

test("the weekday is short and in English", () => {
  assert.equal(weekdayText(new Date(2026, 0, 5, 12).getTime()), "Mon");
});

test("the parts of a local time are padded", () => {
  const parts = { year: "2026", month: "01", day: "05", hour: "04", minute: "03" };
  assert.deepEqual(localParts(new Date(2026, 0, 5, 4, 3).getTime()), parts);
});
