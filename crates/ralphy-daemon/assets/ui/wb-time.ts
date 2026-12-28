// The one place that shows an instant as a local time (ADR-0096 D8). The
// daemon sends an instant, as RFC 3339 or milliseconds; it becomes a time of
// this browser's zone only here. A value that is no instant gives "".
//
// Each function is one need of a screen; docs/design-system/date-time.md says
// which one to use. They write the format of the browser's language: its order
// of day and month, and its 12 or 24 hours. The month is a number, because a
// month name of another language does not fit the English text around it.

/** An instant: RFC 3339, or milliseconds since 1970. */
export type Instant = string | number;

const DAY = { day: "numeric", month: "numeric" } as const;
const YEAR = { year: "numeric" } as const;
const SECOND = { second: "2-digit" } as const;
const MINUTE_MS = 60_000;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;

// `09:02` on a 24-hour clock and `9:02 AM` on a 12-hour one: `Intl` alone
// writes `9:02` for both (Node 22, ICU 77).
function clock(): Intl.DateTimeFormatOptions {
  const { hour12 } = new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions();
  return { hour: hour12 === true ? "numeric" : "2-digit", minute: "2-digit" };
}

// With no `locale`, the format is that of the browser.
function show(at: Instant, parts: Intl.DateTimeFormatOptions, locale?: string) {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return "";
  return new Intl.DateTimeFormat(locale, parts).format(date);
}

function sameDay(a: Instant, b: Instant) {
  return new Date(a).toDateString() === new Date(b).toDateString();
}

/** `14:02`: a time that is always minutes away. */
export function clockTime(at: Instant) {
  return show(at, clock());
}

/** A moment in a line of text, with only the parts that are not of today:
 * `14:02`, `15/10, 14:02` on another day, `15/10/2025, 14:02` in another year. */
export function momentTime(at: Instant, now: Instant = Date.now()) {
  if (sameDay(at, now)) return clockTime(at);
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return show(at, { ...DAY, ...(sameYear ? {} : YEAR), ...clock() });
}

/** A moment to wait for: `Tue 14:02` in the next days, where a weekday names
 * one day only, else as [`momentTime`]. The weekday is a word of the English text. */
export function nextTime(at: Instant, now: Instant = Date.now()) {
  const wait = new Date(at).getTime() - new Date(now).getTime();
  const weekday = wait > 0 && wait < 6 * DAY_MS && !sameDay(at, now);
  if (!weekday) return momentTime(at, now);
  return `${show(at, { weekday: "short" }, "en")} ${clockTime(at)}`;
}

/** `15/10/2026, 19:48`: a row of a list or a property, always complete. The
 * zone is the browser's unless a test names one. */
export function fullTime(at: Instant, timeZone?: string) {
  return show(at, { ...DAY, ...YEAR, ...clock(), timeZone });
}

/** `15/10/2026, 19:48:07`: a log line or a tooltip, where the order counts. */
export function exactTime(at: Instant) {
  return show(at, { ...DAY, ...YEAR, ...clock(), ...SECOND });
}

/** `15/10/2026`: the day of an instant. */
export function dayText(at: Instant) {
  return show(at, { ...DAY, ...YEAR });
}

/** `15/10/2026` from `2026-10-15`: a date with no time is the same day in
 * each zone. */
export function calendarDay(date: string) {
  return show(date, { ...DAY, ...YEAR, timeZone: "UTC" });
}

/** `15/10` from `2026-10-15`: a column of a chart, where the year is the same
 * on each one. */
export function calendarDayShort(date: string) {
  return show(date, { ...DAY, timeZone: "UTC" });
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

// The parts of a tick when the ticks are `step` ms apart; midnight shows its day.
function tickParts(at: number, step: number): Intl.DateTimeFormatOptions {
  const date = new Date(at);
  if (step >= HOUR_MS && date.getHours() === 0 && date.getMinutes() === 0) return DAY;
  return step < MINUTE_MS ? { ...clock(), ...SECOND } : clock();
}

/** `20:21:05`, `20:21`, or `5/1` at midnight: the ticks of a time axis, `step` ms apart. A
 * time that the tick before has already is "": ticks can be closer than a second. */
export function axisTimes(ticks: number[], step: number): string[] {
  const times = ticks.map((at) => show(at, tickParts(at, step)));
  return times.map((time, i) => (time === times[i - 1] ? "" : time));
}

const pad = (n: number) => String(n).padStart(2, "0");

/** `2026-10-15-1948`: a local time inside a file name. */
export function fileStamp(at: Instant) {
  const d = new Date(at);
  const day = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  return `${day}-${pad(d.getHours())}${pad(d.getMinutes())}`;
}
