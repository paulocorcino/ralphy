/* ---------------------------------------------------------------------------
   The console's placeholder: a console the daemon no longer runs.

   `createPlaceholders(deps)` builds the box of a console that does not run
   (same chrome, same box, no session), relaunches it or attaches it to the
   session that runs it now, brings placeholders back on a resume, and keeps
   the relaunch marks the columns wait for. It reads the console only through
   `deps`. The rules are in `wb-console-placeholder-reads.ts` and the peer rules
   in `wb-console-session.ts`; a live window is `wb-console-spawn.ts` (#621).
--------------------------------------------------------------------------- */
import * as WBConsoleSession from "./wb-console-session.ts";
import { checkoutStillThere, liveSessionFor } from "./wb-console-placeholder-reads.ts";
import { takeOffStage } from "./wb-console-take-down.ts";
import {
  ACTION_LABEL,
  buildVeil,
  mainAction,
  savedScreen,
  showStarting,
  veilUntilOpen,
} from "./wb-console-veil.ts";
import type { Veil } from "./wb-console-veil.ts";
import { WBFleet } from "./wb-fleet.ts";
import type { Group } from "./wb-fleet.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { ChromeRecord } from "./wb-stage-chrome.ts";
import type {
  ConsoleWin,
  DeskRecord,
  ExtentOpts,
  SpawnCarry,
  WindowSnapshot,
} from "./wb-types.d.ts";

const {
  peerReturnDecision,
  peerHost,
  peerOfflineView,
  peerActionLabel,
  heldReturnDecision,
  relaunchRequest,
} = WBConsoleSession;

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
    gearBtn: HTMLButtonElement;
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
  // The door's confirm.
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  // The stage's extent.
  applyExtent: (opts?: ExtentOpts) => void;
  // Tells the console that its window set changed.
  changed: () => void;
};

export function createPlaceholders(deps: PlaceholderDeps) {
  const {
    window,
    document,
    wins,
    budget,
    buildChrome,
    spawnWindow,
    deskOf,
    recordBirth,
    peerGroups,
    wakePeerNow,
    forgetRecord,
    askConfirm,
    applyExtent,
    changed,
  } = deps;

  // Desk ids whose window a relaunch took off the stage and has not put back
  // yet: the columns (`wbColumns`) wait for them instead of dropping them.
  const relaunching = new Set<string | undefined>();
  function isRelaunching(deskId: string) {
    return relaunching.has(deskId);
  }
  // Marks `deskId`, then takes its window off the stage. `spawnOrMissing`
  // clears the mark; a take-down that throws clears it here.
  function markRelaunch(deskId: string, takeDown: () => void) {
    relaunching.add(deskId);
    try {
      takeDown();
    } catch (e) {
      relaunching.delete(deskId);
      throw e;
    }
  }

  // Spawn an agent console, unless the worktree it asks for is gone: then a
  // placeholder SAYS so (#411). A console must never silently land on the
  // primary tree because its own vanished (the #409 gates).
  async function spawnOrMissing(
    req: TerminalOpts,
    label: string | null | undefined,
    repo: string | null | undefined,
    carry: SpawnCarry,
  ) {
    try {
      if ((req.checkout ?? "") !== "" && !(await checkoutStillThere(window, repo, req.checkout))) {
        return spawnPlaceholder({ ...carry, checkout: req.checkout }, req.checkout);
      }
      return spawnWindow(req, label, repo, carry);
    } finally {
      relaunching.delete(carry.id);
    }
  }

  // Bring every placeholder whose console now runs somewhere back as an attached
  // window. ATTACH only — a resume must never launch a vendor CLI. One at a
  // time, so an attach counts as `held` for the next placeholder; one pass at a
  // time, because `visibilitychange` and `online` land together on an iOS resume.
  let reviving: Promise<void> | null = null;
  function revivePlaceholders() {
    if (reviving) return reviving;
    reviving = (async () => {
      for (const w of [...wins]) {
        if (typeof w._revive === "function" && w.isConnected) await w._revive();
      }
    })().finally(() => {
      reviving = null;
    });
    return reviving;
  }

  // An agent console the daemon no longer runs: same chrome, same box, no
  // session — one click relaunches into this very record, unless the console
  // runs by now (another device started it), in which case it attaches.
  // `missing` names a worktree that no longer exists (#411): the button
  // relaunches on the PRIMARY tree, explicitly by its label. `refused` (a
  // `{ message }`) is a launch a peer refused. A box for a peer project says
  // what its peer's fleet state is, and redraws on every fleet read.
  // `held.unheard`: restored while the session list did not hear from its
  // peer, so whether it runs is not known; it asks again on each fleet read.
  function spawnPlaceholder(
    record: SpawnCarry,
    missingAt?: string | null,
    refused?: { message: string | null } | null,
    held?: { unheard?: boolean },
  ) {
    let missing = missingAt ?? "";
    const { win, body, gearBtn, closeBtn } = buildChrome(
      record.agent,
      record.repo,
      record,
      record.kind,
    );
    win.classList.add("placeholder");
    // Nothing runs here to restart: the button is the one action.
    gearBtn.hidden = true;

    const note = document.createElement("div");
    note.className = "session-offline";
    const text = document.createElement("p");
    text.textContent =
      record.kind === "console"
        ? "This console is not running."
        : "This agent console is not running.";
    const btn = document.createElement("button");
    btn.className = "session-reconnect";
    // What the click does, once this daemon says: Continue or Start new.
    let relaunchLabel = "Relaunch";
    btn.textContent = relaunchLabel;
    // The popup offers it too: a relaunch reuses this record's id, so the
    // popup's members stay the fence's snapshot (ADR-0051 §8, amended
    // 2026-10-05). Only a click launches, there and here (ADR-0083 D13).
    note.append(text, btn);
    body.append(note);
    // The saved screen, when there is one, covers the note: a click in it
    // starts the console, as the button does.
    let veil: Veil | null = null;
    const unveil = () => {
      veil?.layer.remove();
      veil = null;
      win.classList.remove("veiled");
    };
    const putVeil = (screen: string | null, action: MainAction | null) => {
      if (screen === null || !win.isConnected || missing || btn.disabled) return;
      if (peerAction !== "relaunch") return;
      const made = buildVeil(document, screen, action);
      made.layer.addEventListener("click", (e: MouseEvent) => {
        showStarting(made);
        void onRelaunchClick(e);
      });
      veil = made;
      win.classList.add("veiled");
      body.append(made.layer);
    };
    const daemon = WBFleet.refDaemon(record.repo);
    void Promise.all([savedScreen(record.id, daemon), mainAction(record.id, daemon)]).then(
      ([screen, action]) => {
        if (action) relaunchLabel = ACTION_LABEL[action];
        if (peerAction === "relaunch" && !missing) btn.textContent = relaunchLabel;
        putVeil(screen, action);
        return null;
      },
    );

    // The peer's words. `peerAction` is the button's action ("wake", "retry",
    // "relaunch"); the box starts as "not running" until the fleet says more.
    type BoxAction = WBConsoleSession.PeerAction | "relaunch";
    let peerAction: BoxAction = "relaunch";
    let wasOffline = false;
    let shown: Parameters<typeof show>[0] | null = null;
    let detail: HTMLDetailsElement | null = null;
    let detailText: HTMLParagraphElement | null = null;
    const show = (view: { text: string; detail: string; action: BoxAction }) => {
      shown = view;
      if (view.action !== "relaunch") unveil();
      text.textContent = view.text;
      peerAction = view.action;
      const label = view.action === "relaunch" ? relaunchLabel : peerActionLabel(view.action);
      btn.hidden = !label;
      if (label) btn.textContent = label;
      if (!detail) {
        detail = document.createElement("details");
        detail.className = "session-detail";
        const summary = document.createElement("summary");
        summary.textContent = "Details";
        detailText = document.createElement("p");
        detail.append(summary, detailText);
        note.append(detail);
      }
      if (detailText) detailText.textContent = view.detail || "";
      detail.hidden = !view.detail;
    };
    const showPeer = () => {
      // A click in flight owns the box; a missing worktree says something else.
      if (!daemon || missing || btn.disabled || !win.isConnected) return;
      const group = peerGroups.get(daemon);
      if (!group) return;
      const available = WBFleet.available(group);
      // The fleet may call the peer available while its session list timed
      // out: a held box asks the list itself, and never waits for `wasOffline`.
      if (unheard && available) {
        void askHeld();
        return;
      }
      if (!available) wasOffline = true;
      showPeerTurn(group, available);
    };
    // What the box does with the fleet's latest word on the peer: offer a
    // relaunch, or say that the peer is offline or refused.
    function showPeerTurn(group: Group, available: boolean) {
      if (peerReturnDecision({ available, wasOffline }) === "offer") {
        show({
          text: `${peerHost(group, record.environment)} is back.`,
          detail: "",
          action: "relaunch",
        });
        return;
      }
      if (available && !refused) return;
      show(
        peerOfflineView(
          available ? null : group,
          refused?.message,
          peerHost(group, record.environment),
        ),
      );
    }
    if (refused) {
      show(
        peerOfflineView(
          null,
          refused.message,
          peerHost(peerGroups.get(daemon), record.environment),
        ),
      );
    }
    let unheard = daemon !== "" && held?.unheard === true;
    // The box says why it waits: the list did not hear from the peer. "Try
    // again" asks the list again, and launches only when the list heard from
    // the peer and the console does not run there.
    const showUnheard = () => {
      show({
        text: `${peerHost(peerGroups.get(daemon), record.environment)} does not answer.`,
        detail: "",
        action: "retry",
      });
    };
    if (unheard) showUnheard();
    // One question at a time: fleet reads arrive every 30 s and on every
    // `peers.dirty`, and an answer must be acted on once.
    let asking = false;
    const askHeld = async () => {
      if (asking) return;
      asking = true;
      try {
        const session = await check();
        if (!win.isConnected || btn.disabled || !unheard) return;
        const turn = heldReturnDecision({ session });
        if (turn === "stay") {
          showUnheard();
          return;
        }
        unheard = false;
        if (turn === "attach" && session) attach(session);
        else {
          show({
            text: `${peerHost(peerGroups.get(daemon), record.environment)} is back.`,
            detail: "",
            action: "relaunch",
          });
        }
      } finally {
        asking = false;
      }
    };
    win._peerRefresh = showPeer;

    const markMissing = (name: string | null | undefined) => {
      missing = name ?? "";
      unveil();
      win.classList.add("missing-checkout");
      text.textContent = `Worktree ${name} no longer exists.`;
      btn.textContent = "Relaunch in primary";
    };
    if (missing) markMissing(missing);
    // A placeholder restored for a recorded worktree asks whether that tree is
    // still there (no spawn), so the box says "gone" on load, not on the click.
    else if ((record.checkout ?? "") !== "") {
      void checkoutStillThere(window, record.repo, record.checkout).then((there) => {
        if (!there && win.isConnected) markMissing(record.checkout);
        return null;
      });
    }

    // `respawn`: the same desk id comes back at once, and the spawn announces
    // it. Announcing the gap would take the console out of its column
    // (ADR-0051 §5) and promote the next one to the maximize.
    const drop = (respawn?: boolean) => {
      takeOffStage({ wins, budget, applyExtent }, win, "placeholder take-down");
      if (respawn !== true) changed();
    };
    // The attach `restoreDesk` makes, into this record's id and rect. A session
    // another window drives parks this one as a watcher (`reconnectDecision`).
    const attach = (session: HostedSession) => {
      const carry = deskOf(win);
      drop(true);
      spawnWindow(
        { id: session.id, repo: session.repo },
        session.agent || "console",
        session.repo,
        carry,
      );
    };
    // One check at a time: a click and a resume can arrive together.
    let checking: Promise<HostedSession | null | undefined> | null = null;
    const check = () => {
      checking ??= liveSessionFor(deps, win, record)
        .catch(() => null)
        .finally(() => {
          checking = null;
        });
      return checking;
    };
    win._revive = async () => {
      const session = await check();
      if (session && win.isConnected) attach(session);
    };
    const onRelaunchClick = async (e: MouseEvent) => {
      e.stopPropagation();
      if (btn.disabled) return;
      btn.disabled = true;
      if (peerAction === "wake" && !(await wakeFirst())) return;
      const session = await check();
      if (!win.isConnected) return;
      if (session) {
        attach(session);
        return;
      }
      // A peer console whose list is not known may still run there: a launch
      // would start a second one on a peer without the record join. The box
      // says so and waits for the next read or click.
      if (session === undefined && daemon) {
        btn.disabled = false;
        unheard = true;
        showUnheard();
        return;
      }
      relaunchHere();
    };
    btn.addEventListener("click", (e: MouseEvent) => {
      void onRelaunchClick(e);
    });
    // The store's wake answers when the peer is usable, and reports its own
    // failure; the box then says again what it said. False when the click
    // stops here.
    async function wakeFirst() {
      text.textContent = `Waking ${peerHost(peerGroups.get(daemon), record.environment)}…`;
      const wake = wakePeerNow();
      const woke = typeof wake === "function" && (await wake(daemon));
      if (!win.isConnected) return false;
      if (!woke) {
        btn.disabled = false;
        if (shown) show(shown);
        showPeer();
        return false;
      }
      return true;
    }
    // The agent menu's launch path, reusing this record's id, rect and
    // maximized state — in the recorded worktree unless that is the one that
    // is gone, in which case the button said "primary". For a local record
    // an unreadable session list launches too: the launch then fails as it
    // always did.
    function relaunchHere() {
      const carry = deskOf(win);
      markRelaunch(carry.id, () => {
        drop(true);
      });
      if (missing) carry.checkout = null;
      const req = relaunchRequest({ ...record, checkout: missing ? null : record.checkout });
      const moved = veil ? veilUntilOpen(req, veil) : null;
      const start = async () => {
        const next = await spawnOrMissing(moved?.req ?? req, record.agent, record.repo, carry);
        moved?.place(next);
      };
      void start();
    }
    const closeClicked = async () => {
      // Nothing is running here; the question says so rather than borrowing the
      // live console's warning.
      const ok = await askConfirm({
        title: "Close this console?",
        message: `This ${record.agent} console is not running. Close removes its window.`,
        confirmLabel: "Close",
        danger: true,
      });
      if (ok !== true) return;
      forgetRecord(win._deskId);
      drop();
      WB.emit("console-close", {
        repo: record.repo === undefined || record.repo === "" ? null : record.repo,
        agent: record.agent,
      });
    };
    closeBtn.addEventListener("click", () => {
      void closeClicked();
    });

    wins.add(win);
    budget.trackDormancy(win);
    changed();
    recordBirth(win, record);
    showPeer();
    return win;
  }

  return { isRelaunching, markRelaunch, spawnOrMissing, revivePlaceholders, spawnPlaceholder };
}
