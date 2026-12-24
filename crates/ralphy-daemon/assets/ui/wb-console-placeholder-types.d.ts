/* ---------------------------------------------------------------------------
   The deps of the console's placeholders (`wb-console-placeholder.ts`).
--------------------------------------------------------------------------- */
import type { Group } from "./wb-fleet.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { ChromeRecord } from "./wb-stage-chrome.ts";
import type {
  ConsoleWin,
  DeskRecord,
  DeskWindowFields,
  ExtentOpts,
  SpawnCarry,
  WindowSnapshot,
} from "./wb-types.d.ts";

// What the placeholder reads from the console, and nothing else. Every dep is
// built before it; the spawn, the desk, the detach and the dormancy take its
// functions as lazy arrows.
export type PlaceholderDeps = {
  // The console's page: the daemon's Observe read.
  window: Window;
  // The page the box is made in.
  document: Document;
  // Every console window.
  wins: Set<ConsoleWin>;
  // The GPU budget: the watch a box joins at birth and leaves when it drops.
  budget: {
    trackDormancy: (win: ConsoleWin) => void;
    untrackDormancy: (win: ConsoleWin) => void;
  };
  // The window chrome: the frame, the titlebar, the body and its buttons.
  buildChrome: (
    label: string | null | undefined,
    repo: string | null | undefined,
    desk: ChromeRecord,
    kind: string | null | undefined,
  ) => {
    win: ConsoleWin;
    body: HTMLElement;
    title: HTMLElement;
    closeBtn: HTMLButtonElement;
  };
  // A live window, a window's record, and what a birth writes (`wb-console-spawn.ts`).
  spawnWindow: (
    termOpts: TerminalOpts,
    label: string | null | undefined,
    repo: string | null | undefined,
    desk?: SpawnCarry,
  ) => ConsoleWin;
  deskOf: (win: ConsoleWin) => WindowSnapshot;
  recordBirth: (win: ConsoleWin, carry: SpawnCarry | undefined) => void;
  // The session list, read now.
  readSessions: () => Promise<{ sessions: HostedSession[]; unheard: ReadonlySet<string> }>;
  // The fleet's last answer, grouped by peer: one map for the life of the console.
  peerGroups: Map<string, Group>;
  // The store `projects`' wake of a peer, read at each use.
  wakePeerNow: () => ((daemon: string) => Promise<boolean>) | null;
  // A fresh desk read (`createDesk`).
  reloadDesk: () => Promise<unknown>;
  // The desk records, and the removal of one (`createDeskRecords`).
  loadDesk: () => DeskRecord[];
  forgetRecord: (deskId: string) => void;
  // The desk view, and the write of a window's fields: the Always on switch.
  currentDesk: () => DeskRecord[];
  setWin: (win: ConsoleWin, fields: DeskWindowFields) => void;
  // The door's confirm.
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  // The stage's extent.
  applyExtent: (opts?: ExtentOpts) => void;
  // Tells the console that its window set changed.
  changed: () => void;
};
