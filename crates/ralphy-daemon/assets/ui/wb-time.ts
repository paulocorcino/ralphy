// The one place that shows an instant as a local time (ADR-0096 D8). The
// daemon sends an instant, as RFC 3339 or milliseconds; it becomes a time of
// this browser's zone only here. A value that is no instant gives "".
//
// Each function is one need of a screen; docs/design-system/date-time.md says
// which one to use. They write one form: English, a 24-hour clock, and the
// month as a word, so a day and a month are never confused. Only `axisTimes`
// writes the form of the browser.

/** An instant: RFC 3339, or milliseconds since 1970. */
export type Instant = string | number;

const CLOCK = { hour: "2-digit", minute: "2-digit", hourCycle: "h23" } as const;
const DAY = { day: "numeric", month: "short" } as const;
const YEAR = { year: "numeric" } as const;
const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

function show(at: Instant, parts: Intl.DateTimeFormatOptions) {
  const date = new Date(at);
  return Number.isNaN(date.getTime()) ? "" : date.toLocaleString("en-GB", parts);
}

function sameDay(a: Instant, b: Instant) {
  return new Date(a).toDateString() === new Date(b).toDateString();
}

/** `14:02`: a time that is always minutes away. */
export function clockTime(at: Instant) {
  return show(at, CLOCK);
}

/** A moment in a line of text, with only the parts that are not of today:
 * `14:02`, `15 Oct, 14:02` on another day, `15 Oct 2025, 14:02` in another year. */
export function momentTime(at: Instant, now: Instant = Date.now()) {
  if (sameDay(at, now)) return clockTime(at);
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return show(at, { ...DAY, ...(sameYear ? {} : YEAR), ...CLOCK });
}

/** A moment to wait for: `Tue 14:02` in the next days, where a weekday names
 * one day only, else as [`momentTime`]. */
export function nextTime(at: Instant, now: Instant = Date.now()) {
  const wait = new Date(at).getTime() - new Date(now).getTime();
  const weekday = wait > 0 && wait < 6 * DAY_MS && !sameDay(at, now);
  if (!weekday) return momentTime(at, now);
  return `${show(at, { weekday: "short" })} ${clockTime(at)}`;
}

/** `15 Oct 2026, 19:48`: a row of a list or a property, always complete. The
 * zone is the browser's unless a test names one. */
export function fullTime(at: Instant, timeZone?: string) {
  return show(at, { ...DAY, ...YEAR, ...CLOCK, timeZone });
}

/** `15 Oct 2026, 19:48:07`: a log line or a tooltip, where the order counts. */
export function exactTime(at: Instant) {
  return show(at, { ...DAY, ...YEAR, ...CLOCK, second: "2-digit" });
}

/** `15 Oct 2026`: the day of an instant. */
export function dayText(at: Instant) {
  return show(at, { ...DAY, ...YEAR });
}

/** `15 Oct 2026` from `2026-10-15`: a date with no time is the same day in
 * each zone. */
export function calendarDay(date: string) {
  return show(date, { ...DAY, ...YEAR, timeZone: "UTC" });
}

/** `8d 21h`, `2h 14m`, `5m`, `12s`: how long something has run, from seconds. A
 * value that is missing or under zero is `0s`. */
export function runningTime(seconds: number | null | undefined) {
  const s = Math.max(0, Math.floor(seconds == null || Number.isNaN(seconds) ? 0 : seconds));
  const d = Math.floor(s / 86_400);
  const h = Math.floor((s % 86_400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  return m > 0 ? `${m}m` : `${s}s`;
}

// The labels of an axis whose ticks are `step` ms apart; midnight shows its day.
function axisParts(date: Date, step: number): Intl.DateTimeFormatOptions {
  const midnight = date.getHours() === 0 && date.getMinutes() === 0;
  if (step >= HOUR_MS && midnight) return { day: "numeric", month: "numeric" };
  return { timeStyle: step < MINUTE_MS ? "medium" : "short" };
}

/** `20:21:05` or `8:21:05 PM`: the ticks of a time axis, `step` ms apart, in the format of
 * the browser's language. The locale is the browser's unless a test names one. */
export function axisTimes(ticks: number[], step: number, locale?: string): string[] {
  return ticks.map((at) => {
    const date = new Date(at);
    return date.toLocaleString(locale, axisParts(date, step));
  });
}

const pad = (n: number) => String(n).padStart(2, "0");

/** `2026-10-15-1948`: a local time inside a file name. */
export function fileStamp(at: Instant) {
  const d = new Date(at);
  const day = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  return `${day}-${pad(d.getHours())}${pad(d.getMinutes())}`;
}
