// The one module that writes a number for a reader, in the format of the
// browser's language: `155.9 GB` or `155,9 GB`. One function for each need;
// docs/design-system/numbers.md says which to use. The units and the words stay
// in English, as the text of the page. A CSS value and a value that goes to the
// daemon do not pass here.

const MIB = 1024 ** 2;
const GIB = 1024 ** 3;
const SIZE_UNITS = ["KB", "MB", "GB", "TB"];
const RATE_UNITS = ["B/s", "KB/s", "MB/s", "GB/s"];

// Kept, because a new formatter costs about 27 µs and a full Ledger writes
// 2,000 numbers (Node 22, 2026-12-28).
const formats = new Map<string, Intl.NumberFormat>();

// `n` with at least `least` and at most `most` decimals.
function write(n: number, least: number, most: number): string {
  const key = `${least}-${most}`;
  let format = formats.get(key);
  if (format === undefined) {
    format = new Intl.NumberFormat(undefined, {
      minimumFractionDigits: least,
      maximumFractionDigits: most,
    });
    formats.set(key, format);
  }
  return format.format(n);
}

/** A whole number, in groups of thousands: `5,240`. */
export const count = (n: number) => write(n, 0, 0);

/** A measure, always with `digits` decimals: `12.0`. */
export const decimal = (n: number, digits = 1) => write(n, digits, digits);

/** A setting or a tick, with only the decimals it has, at most three: `0.5`, `2`. */
export const plain = (n: number) => write(n, 0, 3);

// `value` in the largest unit of `units` that keeps it at 1 or more; `units[0]` is the first step.
function inUnits(value: number, units: string[]): [number, string] {
  let rest = value;
  let step = 0;
  while (rest >= 1024 && step < units.length - 1) {
    rest /= 1024;
    step += 1;
  }
  return [rest, units[step] ?? ""];
}

/** The size of a file, its number and its unit: `12.4` and `KB`, or `940` and `bytes`. */
export function fileSizeParts(bytes: number): [string, string] {
  if (bytes < 1024) return [count(bytes), bytes === 1 ? "byte" : "bytes"];
  const [value, unit] = inUnits(bytes / 1024, SIZE_UNITS);
  return [decimal(value), unit];
}

/** The size of a file: `12.4 KB`, or `940 bytes` under 1 KB. Units are
 * 1024 bytes, as the file manager of the system shows them. */
export const formatSize = (bytes: number) => fileSizeParts(bytes).join(" ");

/** Every byte of a size: `12,698 bytes`. */
export const exactBytes = (bytes: number) => `${count(bytes)} ${bytes === 1 ? "byte" : "bytes"}`;

/** The size of a file, then the exact bytes: `12.4 KB (12,698 bytes)`. */
export function formatBytes(bytes: number) {
  const short = formatSize(bytes);
  return bytes < 1024 ? short : `${short} (${exactBytes(bytes)})`;
}

/** Bytes as GB with no unit, for an amount beside its whole: `6.0 of 16.0 GB`. */
export const gigabytes = (bytes: number) => decimal(bytes / GIB);

/** Bytes as a narrow table cell shows them: `940 B`, `212 MB`, `1.2 GB`. */
export function memorySize(bytes: number): string {
  if (bytes >= GIB) return `${gigabytes(bytes)} GB`;
  if (bytes >= MIB) return `${count(bytes / MIB)} MB`;
  return bytes < 1024 ? `${count(bytes)} B` : `${count(bytes / 1024)} KB`;
}

/** Bytes per second as a number with one decimal and its unit, in steps of 1024. */
export function rateParts(bytes: number): [string, string] {
  const [value, unit] = inUnits(bytes, RATE_UNITS);
  return [decimal(value), unit];
}

/** `950`, `2.4k`, `150k`, `1.3M`: a count short enough for the bar of the editor. */
export function shortCount(n: number) {
  if (n < 1000) return count(n);
  if (n < 1_000_000) return `${shortDecimal(n / 1000)}k`;
  return `${shortDecimal(n / 1_000_000)}M`;
}

// One decimal under 10, none from there: `2.4`, `150`.
const shortDecimal = (v: number) => (v < 10 ? decimal(v) : count(v));

/** A volume of tokens: `912`, `12.4k`, `1.2M`. The steps are those of the terminal. */
export function tokenCount(n: number) {
  if (n < 1000) return count(n);
  return n < 1_000_000 ? `${decimal(n / 1000)}k` : `${decimal(n / 1_000_000)}M`;
}

/** A part from 0 to 1 as a percentage: `38.2%`; `—` when there is nothing to divide by. */
export const share = (part: number | null | undefined) =>
  part == null ? "—" : `${decimal(part * 100)}%`;

/** A cost: `$2,350.59`, with a `+` when it is only a floor. A cost with no known price is
 * `~$?`, never `$0`, which would hide the spend (ADR-0034 D3). */
export const money = (usd: number | null | undefined, floor = false) =>
  usd == null ? "~$?" : `$${decimal(usd, 2)}${floor ? "+" : ""}`;
