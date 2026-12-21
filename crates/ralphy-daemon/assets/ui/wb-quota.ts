/* ---------------------------------------------------------------------------
   The plan quota of the Consoles menu: the poll of `GET /api/quota` and the
   view of one menu row (the ring, its empty slot and its details).

   The daemon picks every number (ADR-0098 D8, D15 to D18): the page only
   draws the reply. The poll asks while the page is visible and a project is
   open (D6): every 60 s, at once when the page is shown again, on login and
   when the open project changes, and after 5 s while an agent has a read
   that runs.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { ageText } from "./wb-attention.ts";

/** A limit of a reading (`quota/fold.rs`). */
export type QuotaLimit = {
  group: string | null;
  window: "five_hour" | "weekly" | "other";
  minutes: number | null;
  used_percent: number;
  resets_at: string | null;
};
export type QuotaReading = {
  taken_at: string;
  ring: { percent: number; five_hour_full: boolean; group: string | null };
  limits: QuotaLimit[];
};
export type QuotaAgent = { agent: string; reading_now: boolean; reading: QuotaReading | null };
/** The reply of `GET /api/quota` (`routes/api_quota.rs`). */
export type QuotaReply = { enabled: boolean; agents: QuotaAgent[] };

/** One line of the details. The first line of a group carries the group's heading. */
export type QuotaDetail = {
  key: string;
  heading: boolean;
  group: string;
  groupCls: string;
  name: string;
  nameCls: string;
  percent: string;
  reset: string;
  percentCls: string;
};

/** What a menu row shows in its quota place. */
export type QuotaView = {
  has: boolean;
  slot: boolean;
  text: string;
  cls: string;
  arc: string;
  clock: boolean;
  details: QuotaDetail[];
  age: string;
};

export const QUOTA_POLL_MS = 60000;
export const QUOTA_READING_NOW_MS = 5000;

const WARN_PERCENT = 80;
const FULL_PERCENT = 100;

const NO_QUOTA: QuotaView = {
  has: false,
  slot: true,
  text: "",
  cls: "",
  arc: "",
  clock: false,
  details: [],
  age: "",
};

function windowName(limit: QuotaLimit): string {
  switch (limit.window) {
    case "weekly":
      return "Weekly";
    case "five_hour":
      return "5 hours";
    case "other":
      return otherName(limit.minutes);
    default: {
      const never: never = limit.window;
      return never;
    }
  }
}

function otherName(minutes: number | null): string {
  if (minutes === null || minutes <= 0) return "Other";
  if (minutes % 1440 === 0) return minutes === 1440 ? "1 day" : `${minutes / 1440} days`;
  if (minutes % 60 === 0) return minutes === 60 ? "1 hour" : `${minutes / 60} hours`;
  return `${minutes} minutes`;
}

/** The reset time: the time of day today, with the weekday on another day. */
export function resetText(resetsAt: string | null, now: number): string {
  if (resetsAt === null) return "";
  const at = Date.parse(resetsAt);
  if (Number.isNaN(at)) return "";
  const date = new Date(at);
  const time = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (date.toDateString() === new Date(now).toDateString()) return `Resets ${time}`;
  // The page text is English (ADR-0078): the weekday too, whatever the browser's language.
  return `Resets ${date.toLocaleDateString("en-US", { weekday: "short" })} ${time}`;
}

function levelCls(percent: number): string {
  if (percent >= FULL_PERCENT) return "is-spent";
  return percent >= WARN_PERCENT ? "is-warn" : "";
}

// The group on the ring is marked only when the reading has several groups.
function ringGroupShown(reading: QuotaReading): boolean {
  return reading.limits.some((l) => l.group !== reading.ring.group);
}

// The limits of no group first, then each group in the order the vendor gave it.
function groupedLimits(limits: QuotaLimit[]): QuotaLimit[] {
  const groups = [...new Set(limits.map((l) => l.group))].toSorted(
    (a, b) => Number(a !== null) - Number(b !== null),
  );
  return groups.flatMap((g) => limits.filter((l) => l.group === g));
}

function hasNoLength(limit: QuotaLimit): boolean {
  return limit.window === "other" && (limit.minutes === null || limit.minutes <= 0);
}

// The groups whose every window has no known length: the group names each of
// their lines, with no heading and no "Other".
function inlineGroups(limits: QuotaLimit[]): Set<string> {
  const groups = new Set(limits.flatMap((l) => (l.group === null ? [] : [l.group])));
  return new Set([...groups].filter((g) => limits.every((l) => l.group !== g || hasNoLength(l))));
}

/** The lines of the details of `reading`, at `now` (ms). */
export function quotaDetails(reading: QuotaReading, now: number): QuotaDetail[] {
  const marked = ringGroupShown(reading);
  const inline = inlineGroups(reading.limits);
  return groupedLimits(reading.limits).map((limit, i, all) => {
    const window = windowName(limit);
    const group = limit.group ?? "";
    const groupCls = marked && limit.group === reading.ring.group ? "is-ring" : "";
    const inlined = inline.has(group);
    return {
      key: `${group}\n${window}`,
      heading: !inlined && group !== "" && all[i - 1]?.group !== limit.group,
      group,
      groupCls,
      name: inlined ? group : window,
      nameCls: inlined ? groupCls : "",
      percent: `${Math.round(limit.used_percent)}%`,
      reset: resetText(limit.resets_at, now),
      percentCls: limit.used_percent >= FULL_PERCENT ? "is-spent" : "",
    };
  });
}

/** The last line of the details: how long ago the reading was taken. */
export function readingAge(takenAt: string, now: number): string {
  const age = ageText(takenAt, now);
  if (age === "") return "";
  return age === "Now" ? "Read just now" : `Read ${age} ago`;
}

function ringCls(reading: QuotaReading, percent: number): string {
  const full = reading.ring.five_hour_full ? "is-full" : "";
  return [levelCls(percent), full].filter((c) => c !== "").join(" ");
}

/** The quota place of a menu row: `hasQuota` from the roster, `agent` from
 * the last reply, `now` in ms, `enabled` from the reply. A daemon with the
 * reading off shows no ring, and the row keeps its slot (D21). */
export function quotaView(
  hasQuota: boolean,
  agent: QuotaAgent | undefined,
  now: number,
  enabled: boolean,
) {
  if (!hasQuota || !enabled) return NO_QUOTA;
  const reading = agent?.reading ?? null;
  if (reading === null) {
    return { ...NO_QUOTA, has: true, slot: false, text: "-", cls: "is-empty", arc: "0 100" };
  }
  const percent = Math.min(FULL_PERCENT, Math.max(0, Math.round(reading.ring.percent)));
  return {
    has: true,
    slot: false,
    text: String(percent),
    cls: ringCls(reading, percent),
    arc: `${percent} 100`,
    clock: reading.ring.five_hour_full,
    details: quotaDetails(reading, now),
    age: readingAge(reading.taken_at, now),
  };
}

/** The reply for the project `repo`, or `null` when the daemon did not give one. */
export async function readQuota(repo: string): Promise<QuotaReply | null> {
  try {
    const r = await apiFetch("GET /api/quota?repo", { query: { repo } });
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  }
}

type PollWindow = Pick<Window, "setTimeout" | "clearTimeout" | "addEventListener">;
type PollDocument = Pick<Document, "visibilityState" | "addEventListener">;

export type QuotaPollDeps = {
  repo: () => string | null;
  read: (repo: string) => Promise<QuotaReply | null>;
  show: (repo: string, reply: QuotaReply) => void;
};

/** Starts the poll. It asks at once on start, on login and when the open project changes. */
export function startQuotaPoll(win: PollWindow, doc: PollDocument, deps: QuotaPollDeps) {
  let timer = 0;
  let seq = 0;
  const later = (ms: number) => {
    win.clearTimeout(timer);
    timer = win.setTimeout(() => void ask(), ms);
  };
  const ask = async () => {
    later(QUOTA_POLL_MS);
    const repo = deps.repo() ?? "";
    if (doc.visibilityState !== "visible" || repo === "") return;
    const mine = ++seq;
    const reply = await deps.read(repo);
    if (mine !== seq || reply === null) return;
    deps.show(repo, reply);
    if (reply.agents.some((a) => a.reading_now)) later(QUOTA_READING_NOW_MS);
  };
  doc.addEventListener("visibilitychange", () => {
    if (doc.visibilityState === "visible") void ask();
  });
  win.addEventListener("workbench:logged-in", () => void ask());
  win.addEventListener("workbench:project-changed", () => void ask());
  void ask();
}
