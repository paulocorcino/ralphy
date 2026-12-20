import { issues, project, queue, since } from "./sample.ts";

export const phone = matchMedia("(max-width: 560px), (pointer: coarse) and (max-height: 560px)");
const style = getComputedStyle(document.documentElement);
const px = (key: string) => parseFloat(style.getPropertyValue(key));
const width = innerWidth - px("--rail-w") - (phone.matches ? 0 : px("--side-w"));
const top = phone.matches || width < 500 ? 12 : 24;
const height = Math.max(200, innerHeight - (phone.matches ? 40 + 2 * top : 110));
const stacked = width < 920 && !(phone.matches && height < 420 && width >= 516);
const gap = phone.matches ? 12 : stacked ? 18 : 20;
const compact = phone.matches && !stacked;
const available = width - 2 * top;
const leftWidth = compact ? (available - gap) / 2 : Math.min(820, Math.round(width * 0.54));
const mainWidth = stacked ? Math.max(240, available) : leftWidth;
const mainHeight = Math.max(200, Math.min(stacked ? (height - gap) * 0.52 : height, 480));
const rect = (left: number, top: number, width: number, height: number) => ({
  left,
  top,
  width: Math.round(width),
  height: Math.round(height),
});

function makeWindow(id: number, name: string, agent: string, bounds: ReturnType<typeof rect>) {
  return {
    id: "w-" + id,
    repo: project,
    consoleName: name,
    sessionId: id,
    rect: bounds,
    kind: agent === "console" ? "console" : "agent",
    agent,
    ts: Date.now(),
  };
}
const windows = [
  makeWindow(1, "CSV export", "codex", rect(top, top, mainWidth, mainHeight)),
  makeWindow(
    2,
    "Checks",
    "console",
    stacked
      ? rect(
          top,
          top + Math.round(mainHeight) + gap,
          mainWidth,
          Math.max(height - mainHeight - gap, 200),
        )
      : rect(top + mainWidth + gap, top, available - mainWidth - gap, Math.min(height, 400)),
  ),
];
export const sessions = windows.map(({ id, sessionId, agent, kind, consoleName }) => ({
  record: id,
  id: sessionId,
  repo: project,
  agent,
  kind,
  name: consoleName,
  started_at: Math.floor(Date.now() / 1000) - 426,
  daemon_id: "",
  environment: "",
  agent_state: kind === "agent" ? { state: "working", since: since(53) } : undefined,
}));
export const desk = { rev: 1, generation: 1, windows, notes: [], fences: [] };
type DeskChange = {
  op: string;
  type: string;
  record: (typeof windows)[number];
  fields: { session?: { sessionId: number } };
  id: string;
};

export function updateDesk(changes: DeskChange[]) {
  for (const change of changes) {
    if (change.type !== "window") continue;
    const i = windows.findIndex((row) => row.id === change.id);
    if (change.op === "create") windows.push(change.record);
    if (i < 0) continue;
    if (change.op === "set") {
      const { session, ...fields } = change.fields;
      Object.assign(windows[i], fields, session);
    }
    if (change.op === "remove") {
      windows.splice(i, 1);
      const j = sessions.findIndex((row) => row.record === change.id);
      if (j >= 0) sessions.splice(j, 1);
    }
  }
  desk.rev++;
  return desk;
}

const gold = (s: string) => "\x1b[33m" + s + "\x1b[0m";
const grey = (s: string) => "\x1b[90m" + s + "\x1b[0m";
const green = (s: string) => "\x1b[32m" + s + "\x1b[0m";
function runScreen(active: number, planning: boolean) {
  if (mainWidth < 340 || mainHeight < 280 || compact) {
    const status = planning ? "Planning" : "Writing docs";
    return [
      gold("❯") + " ralphy run",
      grey("  atlas / main"),
      "",
      green("  ✓ #71") + " Add export",
      active === 72 ? gold("  › #72") + " Escape fields" : green("  ✓ #72") + " Escape fields",
      active === 72 ? grey("  Running tests…") : gold("  › #73") + " " + status,
    ].join("\r\n");
  }
  const rows = queue.map((number) => {
    const label = issues.find((issue) => issue.number === number)?.title;
    if (number < active) return green("  ✓ #" + number) + "  " + label;
    if (number === active) return gold("  › #" + number) + "  " + label;
    return grey("  ○ #" + number + "  " + label);
  });
  const passed = active === 73;
  return [
    gold("❯") + " ralphy run",
    "",
    grey("  atlas / main     4 issues"),
    ...rows,
    "",
    green("  ✓") + " Quoted fields with commas",
    green("  ✓") + " Escaped double quotes",
    passed ? green("  ✓") + " 4 tests passed" : gold("  ›") + " Running export tests…",
    ...(passed ? [gold("  ›") + (planning ? " Planning #73…" : " Writing docs/export.md")] : []),
  ].join("\r\n");
}
let screen = runScreen(72, false);
let paint: ((text: string) => void) | undefined;
export function showRun(active: number, state: string) {
  screen = runScreen(active, state === "planning");
  paint?.("\x1b[H\x1b[2J" + screen);
}

const checks = phone.matches
  ? [
      gold("❯") + " cargo test",
      grey("  tests/export.rs"),
      "",
      green("  4 passed") + grey(" · 0 failed"),
      gold("❯") + " ",
    ]
  : [
      gold("❯") + " cargo test --test export",
      "",
      grey("  Running tests/export.rs"),
      "  test plain_text ... " + green("ok"),
      "  test empty_fields ... " + green("ok"),
      "  test commas ... " + green("ok"),
      "  test quotes ... " + green("ok"),
      "",
      green("  4 passed") + grey(" · 0 failed"),
      "",
      gold("❯") + " ",
    ];

const encoder = new TextEncoder();
function message(tag: number, body: object) {
  return Uint8Array.of(tag, ...encoder.encode(JSON.stringify(body)));
}

let lastId = 2;
export class PreviewSocket {
  readyState = 0;
  onopen?: () => void;
  onmessage?: (event: { data: ArrayBuffer }) => void;
  private beat?: number;

  constructor() {
    queueMicrotask(() => {
      if (this.readyState !== 0) return;
      this.readyState = 1;
      this.onopen?.();
      let uptime = 8030;
      const tick = () => this.emit(message(3, { uptime_secs: (uptime += 2), name: "Atlas" }));
      tick();
      this.beat = window.setInterval(tick, 2000);
    });
  }
  close() {
    this.readyState = 3;
    clearInterval(this.beat);
  }
  private emit(bytes: Uint8Array) {
    this.onmessage?.({ data: bytes.slice().buffer });
  }
  private deliver(channel: number, body: Uint8Array) {
    const frame = new Uint8Array(6 + body.length);
    frame[0] = 4;
    new DataView(frame.buffer).setUint32(1, channel);
    frame.set(body, 6);
    this.emit(frame);
  }
  private write(channel: number, id: number, text: string) {
    const bytes = encoder.encode(text);
    const output = new Uint8Array(9 + bytes.length);
    output[0] = 1;
    new DataView(output.buffer).setBigUint64(1, BigInt(id));
    output.set(bytes, 9);
    this.deliver(channel, output);
  }
  send(data: Uint8Array) {
    if (data[0] !== 2) return;
    const { verb, payload } = JSON.parse(new TextDecoder().decode(data.slice(1)));
    if (verb !== "channel.open" || payload.kind !== "console") return;
    const { channel, repo, record } = payload;
    const id = payload.id ?? ++lastId;
    if (!payload.id) {
      const kind = payload.console ? "console" : "agent";
      sessions.push({
        id,
        record,
        repo,
        agent: payload.agent ?? "console",
        kind,
        name: payload.name ?? "",
        started_at: Math.floor(Date.now() / 1000),
        daemon_id: "",
        environment: "",
        agent_state: undefined,
      });
    }
    queueMicrotask(() => {
      this.deliver(channel, message(2, { verb: "session-open", payload: { session: id } }));
      if (id === 1) paint = (text) => this.write(channel, id, text);
      const sample = id === 2 ? checks.join("\r\n") : grey("Motion preview · read only");
      this.write(channel, id, id === 1 ? screen : sample);
    });
  }
}
