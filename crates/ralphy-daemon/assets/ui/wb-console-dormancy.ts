/* ---------------------------------------------------------------------------
   The console's dormancy: sleep, wake, the cover rule and the resume.

   `createDormancy(deps)` sleeps a window off the viewport and wakes it on
   return, keeps the covered rule, and resumes every console when the page
   comes back from a suspend. Building it registers no listener: `listen()`
   sets the focus hook and registers the page listeners, and the console
   calls it once, after its desk. `followPageResume()` hands the console's
   resume to the daemon door, which owns the triggers and the stale verdict
   (`onPageResume` in wb-daemon.ts); the console's boot calls it, after the
   entry module built `WBDaemon`. `changed` tells the page that the window
   set changed. It reads the
   console only through `deps`. The rules are `dormancyDecision` in
   `wb-console-session.ts`; the watch and the GPU budget are
   `wb-console-gpu.ts` (#621).
--------------------------------------------------------------------------- */
import * as WBConsoleInput from "./wb-console-input.ts";
import * as WBConsoleSession from "./wb-console-session.ts";
import { isEphemeral } from "./wb-console-ephemeral.ts";
import { dormantAfterMs } from "./wb-console-gpu.ts";
import { inTab } from "./wb-console-place.ts";
import { sendDocument } from "./wb-events.ts";
import { devError } from "./wb-log.ts";
import type { Stack } from "./wb-stage-stack.ts";
import type { WBDeskSync } from "./wb-desk-sync.ts";
import type { ResumeTrigger } from "./wb-resume.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConsoleTerm, ConsoleWin } from "./wb-types.d.ts";

const { keyboardInset } = WBConsoleInput;
const { dormancyDecision } = WBConsoleSession;

// What the dormancy reads from the console, and nothing else.
export type DormancyDeps = {
  // The console's page: `WBDaemon`, the `pagehide` listener and the visual viewport.
  window: Window;
  // The page the listeners and the fresh session bodies are made in.
  document: Document;
  // Every console window.
  wins: Set<ConsoleWin>;
  // The document's z stack (`wb-stage-stack.ts`): `listen()` sets the focus hook.
  stack: Pick<Stack, "setFocusHook">;
  // The desk changes not sent yet: a resume on `online` sends them.
  sync: Pick<ReturnType<typeof WBDeskSync.createSync>, "hasPending">;
  // Shows or hides the key bar of a window. Built later: a lazy arrow.
  applyKeyBar: (win: ConsoleWin) => void;
  // The GPU budget. Built later: a lazy arrow.
  budget: () => { scheduleGpu: () => void };
  // Whether a window fills the viewport. Built later: a lazy arrow.
  fillsViewport: (win: ConsoleWin) => boolean;
  // Whether a window is in full screen. Built later: a lazy arrow.
  isFull: (win: HTMLElement) => boolean;
  // Whether the tab that holds the window is the one on screen.
  windowShown: (win: ConsoleWin) => boolean;
  // Builds the terminal of a window. Built later: a lazy arrow.
  attachTerminal: (body: HTMLElement, opts: TerminalOpts) => ConsoleTerm;
  // Sends the desk changes after `ms`. Built later: a lazy arrow.
  scheduleDeskFlush: (ms?: number) => void;
  // Brings every placeholder whose console runs back as a window. Built later: a lazy arrow.
  revivePlaceholders: () => Promise<void>;
};

export function createDormancy(deps: DormancyDeps) {
  const {
    window,
    document,
    wins,
    stack,
    sync,
    applyKeyBar,
    budget,
    fillsViewport,
    isFull,
    windowShown,
    attachTerminal,
    scheduleDeskFlush,
    revivePlaceholders,
  } = deps;
  // Each console's own resume. The daemon door resumed the page socket
  // first: the consoles' channels ride it (ADR-0082 D4). A stale socket was
  // replaced, each channel ended with it, and its console opened one on the
  // new socket with its byte count; `resume` then finds that open waiting
  // and leaves it.
  function resumeAll(stale: boolean) {
    let woke = 0;
    for (const w of wins) {
      // A placeholder has no terminal, and a window whose session ended latches
      // itself — both decline from inside `resume`.
      if (w._term?.resume(stale) === true) woke += 1;
    }
    return woke;
  }

  // The console's work on each resume of the page. Registered in EVERY
  // document that runs this module (shell and each popup): each owns the
  // sockets of the windows it paints, and nothing else would revive them.
  function onPageResume(stale: boolean, trigger: ResumeTrigger): void {
    resumeAll(stale);
    switch (trigger) {
      // The heartbeat stopped on a page that stayed on screen: no placeholder
      // waited for a return.
      case "heartbeat":
        return;
      case "visible":
        void revivePlaceholders();
        return;
      case "online":
        void revivePlaceholders();
        // Desk changes kept while the link was down go now.
        if (sync.hasPending()) scheduleDeskFlush(0);
        return;
      default: {
        const unreachable: never = trigger;
        return unreachable;
      }
    }
  }
  let following = false;
  function followPageResume() {
    if (following) return;
    following = true;
    window.WBDaemon.onPageResume(onPageResume);
  }

  // Tell the daemon's log that this page went hidden or came back, so a
  // suspended page is not counted as a failed link.
  function notePage(hidden: boolean) {
    for (const w of wins) w._term?.notePage(hidden);
  }

  // The state of a window with no terminal: the mark, and a new `.session-body`.
  //
  // The body is REPLACED, not reused: `attachTerminal` registers its touch
  // handlers on the body node and `term.dispose()` does not remove them, so
  // attaching twice into one div would double every gesture.
  function markAsleep(win: ConsoleWin) {
    win._dormant = true;
    win.classList.add("dormant");
    const stale = win.querySelector(".session-body");
    if (stale) {
      const fresh = document.createElement("div");
      fresh.className = "session-body";
      stale.replaceWith(fresh);
    }
  }

  // Dispose the renderer, keep the window: frame, title, state dot (fed by the
  // `/api/sessions` poll, not this socket) and desk record are untouched.
  function sleepWindow(win: ConsoleWin) {
    const t = win._term;
    if (!t) return false;
    // Carried across the gap, because the handle that knows them is about to go.
    win._dormantSession = t.sessionId;
    win._deskDaemonId = t.daemonId ?? win._deskDaemonId;
    win._dormantWatch = t.watching;
    // `reach` finds a window by `_term.sessionId` OR `_wantsSession`. Without
    // this a "go to session" on a sleeping console would miss its own window
    // and spawn a SECOND one against the same id, which the daemon would park.
    if (t.sessionId != null) win._wantsSession = t.sessionId;
    t.dispose("dormant");
    win._term = null;
    markAsleep(win);
    return true;
  }

  // Rebuild through the shipped factory with the wiring this window was born
  // with. NOT a takeover: the reattach is the ordinary one, so a session another
  // client claimed while this one slept parks visibly instead of being stolen
  // back (ADR-0051 §9). A terminal that cannot be built leaves the window
  // asleep, so the next ask tries again.
  function wakeWindow(win: ConsoleWin) {
    if (!win._dormant) return false;
    const body = win.querySelector<HTMLElement>(".session-body");
    const wiring = win._termWiring;
    if (!body || !wiring || win._dormantSession == null) return false;
    win._dormant = false;
    win.classList.remove("dormant");
    try {
      win._term = attachTerminal(body, {
        ...wiring,
        id: win._dormantSession,
        daemon: win._deskDaemonId,
        watch: win._dormantWatch,
        takeover: false,
      });
    } catch (e) {
      markAsleep(win);
      throw e;
    }
    win._dormantSession = null;
    win._rewire?.(win._term);
    return true;
  }

  // Carry out `dormancyDecision` for one window. The fold owns the rule; this
  // owns the clock, and re-asks when the timer fires — the window may have been
  // focused, maximized or closed meanwhile.
  function applyDormancy(win: ConsoleWin) {
    // The daemon ends a shell in a container that no page is attached to.
    const verdict = isEphemeral(win) ? "hold" : dormancyDecision(dormancyInputs(win));
    if (win._dormantTimer !== null) {
      clearTimeout(win._dormantTimer);
      win._dormantTimer = null;
    }
    if (verdict === "wake") wakeWindow(win);
    budget().scheduleGpu();
    if (verdict === "sleep") {
      win._dormantTimer = setTimeout(() => {
        win._dormantTimer = null;
        if (dormancyDecision(dormancyInputs(win)) === "sleep") sleepWindow(win);
      }, dormantAfterMs());
    }
    return verdict;
  }

  // A console in a tab is in another pane than the stage: it covers no
  // window of the stage, and none covers it (ADR-0037 §3d).
  function isCovered(win: ConsoleWin) {
    if (inTab(win) || fillsViewport(win)) return false;
    for (const other of wins) {
      if (other !== win && !inTab(other) && fillsViewport(other)) return true;
    }
    return false;
  }

  let painting = false;
  // A paint that moves the maximize has a moment with no maximized console. The
  // cover is read after it, so no console wakes at a size it will not have.
  function holdCover(paint: () => void) {
    painting = true;
    try {
      paint();
    } finally {
      painting = false;
      refreshCover();
    }
  }

  // Re-ask only the windows whose cover changed: `applyDormancy` restarts the
  // grace period, and the callers run on every columns repaint. One window that
  // throws while it wakes does not stop the next ones (#904, #925).
  function refreshCover() {
    if (painting) return;
    for (const win of wins) {
      const covered = isCovered(win);
      if (covered === (win._covered === true)) continue;
      win._covered = covered;
      try {
        // The size it kept while covered goes now, on the next frame.
        if (!covered) win._term?.uncovered();
        applyDormancy(win);
      } catch (e) {
        devError("a console could not follow its cover", e);
      }
    }
  }

  // The live reading of one window, handed to the pure fold.
  function dormancyInputs(win: ConsoleWin) {
    return {
      // Unobserved windows have never been told; treat them as visible, which
      // is the reading that changes nothing.
      // The observer watches the stage's viewport; a console in a tab fills
      // its own pane.
      intersecting: inTab(win) || win._visible,
      covered: isCovered(win),
      dormant: win._dormant,
      maximized: win.classList.contains("maximized") || win.classList.contains("column"),
      fullscreen: isFull(win),
      focused: win.classList.contains("focused"),
      hasTerminal: win._term !== null,
      ended: win.classList.contains("ended"),
      // NOT `sessionIdOf`: only these two sources survive `sleepWindow`. A
      // spawned-but-silent console with only `_wantsSession` would sleep with
      // nothing for `wakeWindow` to reattach to, and never come back.
      sessionId: win._term?.sessionId ?? win._dormantSession ?? null,
      tabShown: windowShown(win),
    };
  }

  // The page listeners. Registered once, by the console, after the desk
  // read has started.
  function listen() {
    // This console's work when the stack moves the focus.
    stack.setFocusHook({
      blurred: (w) => {
        // Focus held it awake (`dormancyDecision` D2); the observer will not
        // report a window that did not move.
        if (wins.has(w)) applyDormancy(w);
      },
      // On top now, so first in line for a context. The `applyDormancy` above
      // asks too, but not when the focus came from a note card.
      focused: () => {
        budget().scheduleGpu();
      },
    });
    // Only the daemon's log reads this; the resume is the daemon door's. The
    // console is built before `WBDaemon`, so on a return this listener runs
    // before the door's, and `shown` goes out on the old socket.
    document.addEventListener("visibilitychange", () => {
      notePage(document.visibilityState !== "visible");
    });
    // A page that closes, or that iOS freezes, may fire only this one.
    window.addEventListener("pagehide", () => {
      notePage(true);
    });
    // No `pageshow`: a document holding an open WebSocket is not bfcache-eligible,
    // so the restore this would catch cannot happen here.

    // The key-bar setting changed. The shell re-emits every save on
    // `workbench:action`. A detached popup never receives it (its `WB.emit` posts
    // to the opener) and reads no store, so its bar stays on auto.
    document.addEventListener("workbench:action", (e: DocumentEventMap["workbench:action"]) => {
      if (e.detail.action !== "setting-change" || e.detail.key !== "consoles.key_bar") return;
      for (const w of wins) applyKeyBar(w);
    });
    // The canvas tab changed: a hidden Consoles tab sleeps its consoles, a
    // shown one wakes those on screen. No observer reports a `visibility` change.
    document.addEventListener("workbench:tab-shown", () => {
      for (const w of wins) applyDormancy(w);
    });

    // Publish the keyboard inset. The popup and the node harness load this module
    // without `visualViewport`; absent, `--kb-inset` keeps the stylesheet's
    // `:root` default of 0px.
    const vv = window.visualViewport;
    if (vv) {
      const publishInset = () => {
        // iOS PANS rather than resizes: with the visual viewport scrolled down, a
        // window sized to the remaining height starts above the visible region,
        // titlebar included. Scroll back first, then measure; `offsetTop` is still
        // subtracted because the scroll lands a frame later.
        if (vv.offsetTop > 0) window.scrollTo(0, 0);
        const px = keyboardInset({
          innerHeight: window.innerHeight,
          height: vv.height,
          offsetTop: vv.offsetTop,
          scale: vv.scale,
        });
        document.documentElement.style.setProperty("--kb-inset", px + "px");
      };
      vv.addEventListener("resize", publishInset);
      vv.addEventListener("scroll", publishInset);
      // The inset must HEAL: on an iPad the keyboard rising kicks the document
      // out of fullscreen, a transition the visual viewport does not always
      // report, and a stale `--kb-inset` keeps every maximized console short.
      document.addEventListener("fullscreenchange", publishInset);
      window.addEventListener("orientationchange", publishInset);
      window.addEventListener("resize", publishInset);
      // A terminal that has LOST focus cannot be the reason a keyboard is up.
      document.addEventListener("focusout", () => {
        setTimeout(publishInset, 250);
      });
    }
  }

  function changed() {
    // A close takes a full bleed away without moving the windows under it, so
    // the observer has nothing to report.
    refreshCover();
    const count = [...wins].filter((win) => !isEphemeral(win)).length;
    sendDocument(document, "workbench:consoles-changed", { count });
  }

  return {
    resumeAll,
    applyDormancy,
    isCovered,
    refreshCover,
    holdCover,
    listen,
    followPageResume,
    changed,
  };
}
