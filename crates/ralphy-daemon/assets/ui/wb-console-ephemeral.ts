/* ---------------------------------------------------------------------------
   The ephemeral console (ADR-0105 D15): a shell in a container, or the pull of an
   image. It is a free console in a tab of its own, and it ends when the tab closes. The desk never
   keeps it: `isEphemeral` is the one test, and every reader of the session list
   and every writer of a desk record asks it.

   `createEphemeral(deps)` opens a shell, hears `workbench:containers-pull` from the
   time the consoles boot, and shows again a console that still runs when the page
   loads. When a pull ends, `workbench:containers-operated` makes the lists be read
   again. The tab carries `end`, which `closeTab` of the store `tabs` calls.
   `createSpawn` (`wb-console-spawn.ts`) builds it.
   --------------------------------------------------------------------------- */
import { closeOnDaemon } from "./wb-console-close.ts";
import { consoleTab, consoleTabId } from "./wb-console-tabs.ts";
import { takeOffStage } from "./wb-console-take-down.ts";
import type { TakeDownDeps } from "./wb-console-take-down.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";
import { WBWindowState } from "./wb-window-state.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConsoleWin, SpawnCarry } from "./wb-types.d.ts";

const { sessionIdOf, watchingOf } = WBWindowState;

const NOTE = "Not saved · closes with the tab";
const MAY_STILL_RUN = "The shell may still run in the container.";
const NOT_ENDED: Record<Kind, string> = {
  shell: "Could not close the shell. It ends by itself in 15 minutes.",
  pull: "Could not close the pull. It ends by itself in 15 minutes.",
};
// A tab gives the window its box, so the window has none of its own.
const NO_BOX = { left: 0, top: 0, width: 0, height: 0 };

/** Whether a session, or the window or the record of one, is of this kind. */
export function isEphemeral(of: { ephemeral?: boolean; _ephemeral?: boolean }): boolean {
  return of.ephemeral === true || of._ephemeral === true;
}

/** The container to open a shell in, and the name its tab says. */
export type ShellTarget = {
  /** `null` for this daemon when it has no identity. */
  daemon: string | null;
  engine: string;
  container: string;
  name: string;
};

/** The image to pull, and the engine that gets it: the `detail` of
 * `workbench:containers-pull`. */
export type PullTarget = { daemon: string | null; engine: string; reference: string };

/** What runs in the console. */
type Kind = "shell" | "pull";

export type EphemeralDeps = TakeDownDeps & {
  /** Where `workbench:containers-pull` is heard. */
  document: Document;
  changed: () => void;
  toast: (opts: { text: string }) => void;
  spawnWindow: (
    asked: TerminalOpts,
    label: string,
    repo: string | undefined,
    desk: SpawnCarry,
  ) => ConsoleWin;
};

const tabs = () => window.Alpine.store("tabs");

// A shell is not started again, and its tab holds no second console.
function dress(win: ConsoleWin) {
  win._restart = null;
  win._relaunchIn = null;
  win._colBtn = null;
  for (const button of win.querySelectorAll(".session-new, .session-column")) button.remove();
  const note = document.createElement("span");
  note.className = "badge";
  note.textContent = NOTE;
  win.querySelector(".session-actions")?.prepend(note);
}

/** The strip with the words of the engine, over a shell that did not open or did not end. */
function showEngineText(win: ConsoleWin, refusal: string | null, engineText: string) {
  if (engineText === "") return;
  const strip = document.createElement("div");
  strip.className = "session-engine-text more-line";
  const cause = document.createElement("span");
  cause.textContent = refusal === null ? MAY_STILL_RUN : WBFail.sentence(refusal);
  const more = document.createElement("span");
  more.className = "more-detail";
  drawMoreDetail(more, engineText);
  strip.append(cause, more);
  win.insertBefore(strip, win.querySelector(".session-body"));
}

export function createEphemeral(deps: EphemeralDeps) {
  const { document: page, wins, changed, toast, spawnWindow } = deps;

  function remove(win: ConsoleWin) {
    win._term?.dispose("window-closed");
    win._term = null;
    takeOffStage(deps, win, "shell close");
    changed();
  }

  // The tab closed. A shell that another page drives keeps running, as a console
  // does; one that the daemon has not announced ends when it does.
  function end(win: ConsoleWin, kind: Kind) {
    win._ending = true;
    const over = win.classList.contains("ended") || watchingOf(win);
    const id = sessionIdOf(win);
    if (!over && id === null) return;
    if (!over && id !== null) {
      void closeOnDaemon(win, id).then((closed) => {
        if (!closed) toast({ text: NOT_ENDED[kind] });
        return null;
      });
    }
    remove(win);
  }

  function spawn(kind: Kind, asked: TerminalOpts, carry: SpawnCarry) {
    const late = () => {
      if (win._ending) end(win, kind);
    };
    const onEnded: TerminalOpts["onEnded"] = (_announced, refusal, facts) => {
      showEngineText(win, refusal, facts?.engineText ?? "");
      if (kind === "pull") sendWindow(window, "workbench:containers-operated");
      late();
    };
    const wired = { ...asked, onSession: late, onEnded };
    const shell = { ...carry, ephemeral: true, kind: "console", rect: NO_BOX };
    const win: ConsoleWin = spawnWindow(wired, "shell", asked.repo ?? undefined, shell);
    dress(win);
    const title = `${carry.consoleName ?? ""} · ${kind}`;
    const tab = consoleTab(consoleTabId(win._deskId), win._deskId, title, [[win._deskId]]);
    tabs().addTab({
      ...tab,
      end: () => {
        end(win, kind);
      },
    });
    return { win, tab: tab.id };
  }

  function openInFront(kind: Kind, asked: TerminalOpts, name: string) {
    const { win, tab } = spawn(kind, asked, { consoleName: name });
    tabs().activate(tab);
    // After the store put the window into its tab.
    void window.Alpine.nextTick(() => {
      win._term?.term.focus();
    });
  }

  /** Open a shell, and bring its tab to the front. */
  function openShell({ daemon, engine, container, name }: ShellTarget) {
    const asked = { console: true, engineShell: { engine, container }, daemon };
    openInFront("shell", asked, name);
  }

  /** Pull an image in a console, and bring its tab to the front. */
  function openPull({ daemon, engine, reference }: PullTarget) {
    const asked = { console: true, enginePull: { engine, reference }, daemon };
    openInFront("pull", asked, reference);
  }

  /** Show the shell or the pull `session`, which ran before this page: a tab, not in
   * front. */
  function showShell(session: HostedSession) {
    const { id, repo, daemon_id: daemonId, environment } = session;
    const same = (win: ConsoleWin) => sessionIdOf(win) === id && win._deskDaemonId === daemonId;
    if ([...wins].some((win) => isEphemeral(win) && same(win))) return;
    spawn(
      session.agent === "pull" ? "pull" : "shell",
      { id, repo, daemon: daemonId },
      { consoleName: session.name ?? "", daemonId, environment },
    );
    tabs().placeConsoleTabs();
  }

  // The dialog of the pull is a component: it says what to pull as an event.
  function hearPulls() {
    page.addEventListener("workbench:containers-pull", (e) => {
      openPull(e.detail);
    });
  }

  return { openShell, showShell, hearPulls };
}
