// The shapes more than one workbench module reads: a rect on the stage, the
// desk layout's records and changes, and a console window. A type that only
// the shell (`app.ts`) reads is in `wb-shell-types.d.ts`. Types only: the
// build skips a `.d.ts` file, so a module imports from here with
// `import type` (#613).
import type { createConsole } from "./wb-console.ts";
import type { createTerminal } from "./wb-console-terminal.ts";
import type { createTitle } from "./wb-console-title.ts";
import type { DeskDeps } from "./wb-desk.ts";
import type { DetachDeps } from "./wb-desk-detach.ts";
import type { Messages } from "./wb-messages.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";
import type { PopupRegistryDeps } from "./wb-desk-popups.ts";
import type { Gestures, Stack } from "./wb-stage-stack.ts";
import type { ViewDeps } from "./wb-stage-view.ts";

// ---- the plane ---------------------------------------------------------------

/** A box in stage pixels: the daemon's `DeskRect`. */
export type Rect = { left: number; top: number; width: number; height: number };

/** A point in stage or client pixels. */
export type Point = { x: number; y: number };

/** A scroll offset, or the top-left corner of a box. */
export type Offset = { left: number; top: number };

/** The size of a viewport or of the stage. */
export type Size = { width: number; height: number };

/** A pointer move, in pixels. */
export type Delta = { dx: number; dy: number };

/** What `applyExtent` may be asked: `grow` never shrinks the stage mid-gesture. */
export type ExtentOpts = { grow?: boolean };

// ---- what a window is spawned from -------------------------------------------

/**
 * The record a console window continues when it is spawned: a desk record, a
 * popup's member, or a live session no record claims (`unrecorded`). Every
 * field may be missing, because each source fills a different part.
 */
export type SpawnCarry = {
  id?: string | undefined;
  repo?: string | null;
  agent?: string | null;
  kind?: string | null;
  rect?: Partial<Rect>;
  max?: boolean;
  locked?: boolean;
  alwaysOn?: boolean;
  consoleName?: string | null;
  checkout?: string | null | undefined;
  daemonId?: string | null;
  environment?: string | null;
  unrecorded?: boolean;
  /** A shell in a container (`wb-console-ephemeral.ts`): it gets no desk record. */
  ephemeral?: boolean;
  /** The live session id; `null` when the window has none. */
  session?: number | null;
};

/** A window as the desk and a popup's snapshot read it (`deskOf`). */
export type WindowSnapshot = SpawnCarry & { id: string; rect: Rect };

// ---- the desk layout ---------------------------------------------------------
// The JSON of `crates/ralphy-daemon/src/desk.rs`. A field with a serde default
// is optional, because a page may leave it out; an `Option` the daemon does
// not serialise when it is `None` is optional too, and a page may send `null`.

/** One console window's record. */
export type DeskRecord = {
  id: string;
  repo?: string;
  agent?: string;
  kind?: string;
  rect: Rect;
  max?: boolean;
  /** Nullable and never the key: a session does not outlive its daemon. */
  sessionId?: number | null;
  daemonId?: string | null;
  environment?: string | null;
  /** The worktree name; `null` is the primary tree. */
  checkout?: string | null;
  locked?: boolean;
  /** The daemon starts the console by itself and keeps it running. */
  alwaysOn?: boolean;
  consoleName?: string | null;
  /** "Tell me when it is done": the daemon clears it when the request opens. */
  doneMark?: boolean;
  ts?: number;
};

/** One fence's record. */
export type DeskFence = {
  id: string;
  name?: string;
  rect: Rect;
  locked?: boolean;
  ts?: number;
};

/** One note card's record: where the card sits, not the note itself. */
export type DeskNote = {
  id: string;
  repo?: string;
  path?: string;
  checkout?: string | null;
  rect: Rect;
  locked?: boolean;
  ts?: number;
};

/** The desk the daemon serves (`DeskStore`). */
export type Desk = {
  rev?: number;
  generation?: number;
  windows: DeskRecord[];
  fences: DeskFence[];
  notes: DeskNote[];
  /** The selected worktree per repo ref. Not sent when it is empty. */
  checkouts?: Record<string, string>;
};

/**
 * The reply to a desk `PUT`: the desk after the changes, the changes it
 * refused one by one, or why it refused the whole batch (`state`, `error`).
 */
export type DeskReply = Partial<Desk> & {
  refused?: { error: string }[];
  state?: string;
  error?: string;
};

/** The three record types a desk change names. */
export type DeskRecordType = "window" | "fence" | "note";

/** The session of a window in a `set`: a reconnect changes all three. */
export type DeskSessionFields = {
  sessionId?: number | null | undefined;
  daemonId?: string | null | undefined;
  environment?: string | null | undefined;
};

/** The fields a `set` may change on a window. */
export type DeskWindowFields = {
  rect?: Rect;
  max?: boolean;
  locked?: boolean;
  alwaysOn?: boolean;
  consoleName?: string;
  doneMark?: boolean;
  /** Present with `null` means "the primary tree"; absent says nothing. */
  checkout?: string | null;
  session?: DeskSessionFields;
};

/** The fields a `set` may change on a fence. */
export type DeskFenceFields = { rect?: Rect; name?: string; locked?: boolean };

/** The file of a note card, as one unit: `(repo, checkout, path)`. */
export type DeskFileFields = { repo: string; path?: string; checkout?: string | null };

/** The fields a `set` may change on a note card. */
export type DeskNoteFields = { rect?: Rect; locked?: boolean; file?: DeskFileFields };

/** One desk change (`desk::apply::Change`), as a page sends it. */
export type DeskChange =
  | { op: "create"; type: "window"; record: DeskRecord }
  | { op: "create"; type: "fence"; record: DeskFence }
  | { op: "create"; type: "note"; record: DeskNote }
  | { op: "set"; type: "window"; id: string; fields: DeskWindowFields }
  | { op: "set"; type: "fence"; id: string; fields: DeskFenceFields }
  | { op: "set"; type: "note"; id: string; fields: DeskNoteFields }
  | { op: "remove"; type: DeskRecordType; id: string }
  | { op: "checkout"; repo: string; name: string }
  | { op: "checkout-clear"; repo: string; ifName: string };

// ---- a console window --------------------------------------------------------

type Terminals = ReturnType<typeof createTerminal>;

/** The live terminal of a console window (`attachTerminal`). */
export type ConsoleTerm = ReturnType<Terminals["attachTerminal"]>;

/** What a window's terminal is built with, kept for a rebuild after sleep. */
export type TermWiring = Parameters<Terminals["attachTerminal"]>[1];

/** What the title shows for a window's session (`sessionPresentation`). */
export type Presentation = ReturnType<ReturnType<typeof createTitle>["sessionPresentation"]>;

/** A tap on the titlebar, kept to find a double tap. */
export type Tap = { t: number; x: number; y: number };

/**
 * The fields `wb-window-state.ts` declares in `FIELDS`: every window is born
 * with all of them (`initWindow`).
 */
export type ConsoleWinFields = {
  /** The desk record this window is. `buildChrome` seeds it on every window. */
  _deskId: string;
  /** The repo ref; `"~"` is the home directory. */
  _deskRepo: string;
  /** The agent; "" when the console names none. */
  _deskAgent: string;
  /** `console` or `agent`. */
  _deskKind: string;
  _deskDaemonId: string | null;
  _deskEnvironment: string | null;
  /** The worktree, from the record, the launch request or the switcher. */
  _deskCheckout: string | null;
  _deskLocked: boolean;
  /** The console name: a label, not an identity. */
  _deskConsoleName: string | null;
  /** The console's place on the stage while it is in its own tab. */
  _tabShadow?: HTMLElement | null;
  /** Adopted from a session with no record: the first act creates it. */
  _deskUnrecorded: boolean;
  /** A shell in a container: never a window of the desk. */
  _ephemeral: boolean;
  /** The worktree the daemon announced on `session-open`. */
  _sessionCheckout: string | null;
  _presentation: Presentation | null;
  /** The title span. */
  _title: HTMLElement | null;
  /** The agent's state dot before the title. */
  _stateDot: HTMLElement | null;
  _maxBtn: HTMLButtonElement | null;
  _colBtn: HTMLButtonElement | null;
  /** Wires a new terminal into the chrome (the key bar). */
  _rewire: ((t: ConsoleTerm) => void) | null;
  /** Restarts the console, in `checkout` when it is not `undefined`; with
   * `startNew`, an agent starts a new conversation. */
  _relaunchIn: ((checkout?: string | null, startNew?: boolean) => void) | null;
  /** New conversation in the title bar and the Consoles view: it asks first.
   * `null` on a stopped console with no conversation to leave. */
  _restart: (() => void) | null;
  /** The Sleep or Start item, `null` on a free console that runs. */
  _sleepItem: (() => MenuItem | null) | null;
  /** What Start runs and its hint, `null` when a click here starts nothing. */
  _startRun: (() => { run: () => void; title: string } | null) | null;
  /** Puts the window at rest after its console stopped: an inactive console. */
  _rest: (() => void) | null;
  /** True while this page ends the console (close, Start new, Deactivate). */
  _ending: boolean;
  _termWiring: TermWiring | null;
  /** `null` while the window is a placeholder or asleep. */
  _term: ConsoleTerm | null;
  /** The agent state its session last reported. */
  _agentState: string | null;
  /** The question of a waiting agent, or the reason of a silent one. */
  _agentDetail: string | undefined;
  /** The session id this window was spawned to attach to. */
  _wantsSession: number | null;
  /** Whether the window is in the viewport. */
  _visible: boolean;
  /** Asleep: its renderer is gone and the fields below carry its session. */
  _dormant: boolean;
  _dormantSession: number | null;
  _dormantWatch: boolean | undefined;
  _dormantTimer: ReturnType<typeof setTimeout> | null;
};

/** A `.session-window` element and the fields the console modules set on it. */
export type ConsoleWin = HTMLElement &
  ConsoleWinFields & {
    /** Asks the placeholder's peer box again. */
    _peerRefresh?: () => void;
    /** Sets the terminal's `inputmode` from the key bar and the keyboard. */
    _applyInputMode?: () => void;
    /** Whether another window fills the viewport over this one. */
    _covered?: boolean;
    /** Attaches a placeholder to its session when the session runs. */
    _revive?: () => Promise<void>;
    /** The pointer type of the last press on the titlebar. */
    _lastPointerType?: string;
    _lastTap?: Tap | null;
  };

/**
 * What an entry module hands `createConsole`. The shell passes nothing; the
 * detached fence page passes all, so it cannot write the desk, the stored
 * view or the detach registry.
 */
export type ConsoleOpts = {
  /** Where the desk changes go (`wb-desk-sink.ts`). */
  deskSink?: DeskDeps["deskSink"];
  /** The per-client view (`WBView`). */
  viewStore?: ViewDeps["viewStore"];
  /** `false`: the page restores no desk and has no fences of its own. */
  autoBoot?: boolean;
  /** `false`: the page launches no session by itself. */
  canLaunch?: boolean;
  /** The detach registry and the lifecycle channel (`wb-detach-link.ts`). */
  detachLink?: DetachDeps["link"] & PopupRegistryDeps["link"];
  /** The page's door for operator messages (`wb-messages.ts`). */
  messages?: Messages;
  /** The document's z stack (`wb-stage-stack.ts`), shared with the note cards. */
  stack?: Stack;
  /** The document's gestures (`wb-stage-stack.ts`), shared with the note cards. */
  gestures?: Gestures;
};

/**
 * An element whose `style.zIndex` is written as a number: the DOM turns the
 * number into a string, and a read gives the string.
 */
export type Stacked = Omit<HTMLElement, "style"> & {
  style: Omit<CSSStyleDeclaration, "zIndex"> & {
    get zIndex(): string;
    set zIndex(value: string | number);
  };
};

/** The five closed-set fields of a note card's look (`applyLook`, `lookOf`). */
export type NoteLook = { tone: string; fill: string; ink: string; font: string; size: string };

/** The editor a note card mounts (`window.CrepeLean.create` resolves with it). */
export type NoteEditor = {
  getMarkdown(): string;
  setReadonly(value: boolean): void;
  destroy(): void;
  /** The ProseMirror root, or `null` when the view is gone. */
  dom(): HTMLElement | null;
  redrawDiagrams(): void;
};

/**
 * The record a note card is built from: a desk record, or a detached fence's
 * member. A never-saved note in a popup carries its text in `draft` and the
 * name it chose in `claim`.
 */
export type NoteSource = DeskNote & { draft?: string; claim?: string | null };

/**
 * A `.note-card` element, with the fields the card keeps on it. `buildCard`
 * sets the first group on every card; the others appear as the card is used.
 */
export type NoteCard = HTMLElement & {
  _noteTone: string;
  _noteFill: string;
  _noteInk: string;
  _noteFont: string;
  _noteSize: string;
  /** The text of the document, with its front matter. */
  _noteMarkdown: string;
  /** The card holds text not yet saved. */
  _noteDirty: boolean;
  /** A write is in flight. */
  _noteInFlight: boolean;
  _noteTimer: ReturnType<typeof setTimeout> | null;
  /** When the file last landed, in Unix milliseconds. */
  _noteSavedAt: number | null;
  /** The session half of the veil: shown since the card opened. */
  _noteRevealed: boolean;
  /** The card's desk record. */
  _noteRecord?: DeskNote;
  /** The record of a card whose record left the desk, or the popup's snapshot. */
  _noteOrphan?: NoteSource | undefined;
  _noteLocked?: boolean;
  _noteEditor?: NoteEditor | null;
  _noteAsleep?: boolean;
  /** Set on teardown, so a late editor is destroyed. */
  _noteGone?: boolean;
  _noteFocusOnMount?: boolean;
  /** A draft was handed to a detach popup: that card is the only writer. */
  _noteHandedOff?: boolean;
  /** The name this card chose and has not written yet. */
  _noteClaim?: string | null;
  _noteClaimSent?: string;
  /** The naming probe in flight. */
  _noteNaming?: Promise<string | null> | null;
  /** The write chain of this card. */
  _noteWrite?: Promise<unknown>;
  /** The rename field aims the card at another file. */
  _notePointing?: boolean;
  /** Built from the stage's records by `render`. */
  _noteListed?: boolean;
  /** The floating box while the card is on top, in viewport pixels. */
  _noteOnTop?: Rect | null;
  /** The card's place on the plane while it floats. */
  _noteShadow?: HTMLElement | null;
};

/**
 * What a note card reads of the consoles: the desk records, the window
 * states and the chrome's drag and resize, and two facts about the page. The
 * entry module passes it as `deps.console` of `createNotes`.
 */
export type CardHost = Pick<
  ReturnType<typeof createConsole>,
  | "notes"
  | "saveNotes"
  | "fenceRecords"
  | "restoreRect"
  | "startResize"
  | "makeDraggable"
  | "raiseMaximized"
  | "isDetached"
  | "jumpToNote"
>;
