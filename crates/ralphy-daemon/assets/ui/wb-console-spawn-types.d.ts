/* ---------------------------------------------------------------------------
   The deps of the console's window birth (`wb-console-spawn.ts`).
--------------------------------------------------------------------------- */
import type { Group } from "./wb-fleet.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { ChromeRecord } from "./wb-stage-chrome.ts";
import type {
  ConsoleTerm,
  ConsoleWin,
  DeskRecord,
  DeskWindowFields,
  ExtentOpts,
  Presentation,
  Rect,
  SpawnCarry,
} from "./wb-types.d.ts";

// What the window birth reads from the console, and nothing else. Every dep
// is built before the spawn, except the placeholder group, built after it
// (`wb-console-placeholder.ts`): lazy arrows.
export type SpawnDeps = {
  // The page the strips are made in.
  document: Document;
  // Every console window.
  wins: Set<ConsoleWin>;
  // The fleet's last answer, grouped by peer: one map for the life of the console.
  peerGroups: Map<string, Group>;
  // The store `projects`' wake of a peer and its fleet read, read at each use.
  wakePeerNow: () => ((daemon: string) => Promise<boolean>) | null;
  readFleetNow: () => (() => void) | null;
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
    gearBtn: HTMLButtonElement;
    closeBtn: HTMLButtonElement;
  };
  // The title: what it says, and its painting.
  sessionPresentation: (
    label: string | null | undefined,
    repo: string | null | undefined,
    prior: { daemonId?: string | null; environment?: string | null } | null | undefined,
    owner:
      | { daemon_id?: string; environment?: string; name?: string | null; checkout?: string | null }
      | null
      | undefined,
  ) => Presentation;
  renderTitle: (win: ConsoleWin, title: HTMLElement, presentation: Presentation) => void;
  // The worktree switcher: its menu, the restart, and the request for the
  // repo's listing.
  closeCheckoutMenu: () => void;
  restartWin: (win: ConsoleWin) => Promise<void>;
  ensureListing: (ref: string | null | undefined, force?: boolean) => void;
  // Builds the key bar of a window and gives back its latch buttons.
  buildKeyBar: (win: ConsoleWin) => {
    ctrlBtn: HTMLButtonElement;
    shiftBtn: HTMLButtonElement;
    selBtn: HTMLButtonElement;
  };
  // Sleeps or wakes a window (`wb-console-dormancy.ts`).
  applyDormancy: (win: ConsoleWin) => unknown;
  // Builds the terminal of a window.
  attachTerminal: (body: HTMLElement, opts: TerminalOpts) => ConsoleTerm;
  // The GPU budget: the watch a window joins at birth and leaves at close.
  budget: {
    dormancyWatch: () => IntersectionObserver | null;
    trackDormancy: (win: ConsoleWin) => void;
    untrackDormancy: (win: ConsoleWin) => void;
  };
  // The door's confirm, and its toast.
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  toast: (opts: { text: string }) => void;
  // The desk record writes (`createDeskRecords`), and whether the desk is full.
  createRecord: (win: ConsoleWin) => void;
  atDeskCap: () => boolean;
  setWin: (win: ConsoleWin, fields: DeskWindowFields) => void;
  forgetRecord: (deskId: string) => void;
  // The desk view, a fresh desk read, and a window whose record left (`createDesk`).
  currentDesk: () => DeskRecord[];
  reloadDesk: () => Promise<unknown>;
  recordLeft: (win: ConsoleWin) => void;
  // The box of a window, and the stage's extent.
  restoreRect: (el: HTMLElement) => Rect;
  applyExtent: (opts?: ExtentOpts) => void;
  // Tells the console that its window set changed.
  changed: () => void;
  // The placeholder group (`wb-console-placeholder.ts`). Built later: lazy arrows.
  spawnPlaceholder: (
    record: SpawnCarry,
    missing?: string | null,
    refused?: { message: string | null } | null,
    held?: { unheard?: boolean },
  ) => ConsoleWin;
  spawnOrMissing: (
    req: TerminalOpts,
    label: string | null | undefined,
    repo: string | null | undefined,
    carry: SpawnCarry,
  ) => Promise<ConsoleWin>;
  markRelaunch: (deskId: string, takeDown: () => void) => void;
};
