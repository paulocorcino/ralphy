// The one place that shows an instant as a local time (ADR-0096 D8). The
// daemon sends an instant, as RFC 3339 or milliseconds; it becomes a time of
// this browser's zone only here. A value that is no instant gives "".

/** An instant: RFC 3339, or milliseconds since 1970. */
export type Instant = string | number;

function show(at: Instant, text: (date: Date) => string) {
  const date = new Date(at);
  return Number.isNaN(date.getTime()) ? "" : text(date);
}

/** The time of day, `14:02`, as the clock of this device shows it. */
export function clockTime(at: Instant) {
  return show(at, (d) => d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
}

/** The date and the time, in the format of this device. */
export function dateTime(at: Instant) {
  return show(at, (d) => d.toLocaleString());
}

/** The date alone, in the format of this device. */
export function dateText(at: Instant) {
  const parts = { year: "numeric", month: "short", day: "numeric" } as const;
  return show(at, (d) => d.toLocaleDateString([], parts));
}

/** The date and the time as `15 Oct 2026, 19:48`, the same on each device, in
 * the zone of the browser unless a test names one. */
export function longDateTime(at: Instant, timeZone?: string) {
  return show(at, (d) =>
    d.toLocaleString("en-GB", {
      day: "numeric",
      month: "short",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
      timeZone,
    }),
  );
}

/** The short weekday, `Tue`: English on each device, as the page is (ADR-0078). */
export function weekdayText(at: Instant) {
  return show(at, (d) => d.toLocaleDateString("en-US", { weekday: "short" }));
}

/** Whether two instants are on one day of this browser's zone. */
export function sameDay(a: Instant, b: Instant) {
  return new Date(a).toDateString() === new Date(b).toDateString();
}

const pad = (n: number) => String(n).padStart(2, "0");

/** The padded parts of a local time, for a text with its own fixed form. */
export function localParts(at: Instant) {
  const d = new Date(at);
  return {
    year: String(d.getFullYear()),
    month: pad(d.getMonth() + 1),
    day: pad(d.getDate()),
    hour: pad(d.getHours()),
    minute: pad(d.getMinutes()),
  };
}
