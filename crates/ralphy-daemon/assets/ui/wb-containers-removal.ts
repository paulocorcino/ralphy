/* ---------------------------------------------------------------------------
   The removal of a container, a compose project or an image (ADR-0105 D10, D16;
   ADR-0073 D2): the "⋯" menu and its dialog.

   `wbContainersRemoval` hears `workbench:containers-menu` and `-remove`. The dialog
   shows the plan that the daemon gave when it opened and sends back what is ticked
   there; only "Read again", after a failure, reads a new one. A removal that runs goes
   on when the dialog closes: its end is then a toast, and the dialog shows it once more
   when it opens for the same target.
   `wb-containers-removal-view.ts` writes what the dialog shows.

   `main.ts` registers it as `wbContainersRemoval` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { queryOf } from "./wb-containers-facts.ts";
import {
  canConfirm,
  endText,
  keyOfTarget,
  outcomeOf,
  refusalText,
  rowsOf,
  summaryText,
  VERBS,
  verbItems,
} from "./wb-containers-removal-view.ts";
import type {
  Outcome,
  RemovalTarget,
  Row,
  TargetKind,
  Ticks,
} from "./wb-containers-removal-view.ts";
import type {
  RemovalItem,
  RemovalPlanReply,
  RemovalReply,
} from "./wb-containers-removal-wire.d.ts";
import { stateText } from "./wb-containers-view.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

const TITLES: Record<TargetKind, { one: string; verb: string; lead: string }> = {
  container: { one: "", verb: "Remove", lead: "A running container is stopped first." },
  project: {
    one: "project ",
    verb: "Remove project",
    lead: "Running containers are stopped first.",
  },
  image: { one: "image ", verb: "Remove", lead: "Every tag of the image goes with it." },
};

const UNREAD = "Could not read what would be removed.";
const FAILED = "Could not remove it.";
const NO_ANSWER = "No answer came, so it may be gone.";

/** The height of the menu with one row, and its distance from its button. */
const MENU_ROOM_PX = 48;

type MenuAsk = { target: RemovalTarget; anchor: HTMLElement };
type Place = { top: string; bottom: string; left: string };
const noPlace = (): Place => ({ top: "0px", bottom: "auto", left: "0px" });

/** Under `anchor`, or over it when it is at the end of the page. */
function placeUnder(anchor: HTMLElement): Place {
  const at = anchor.getBoundingClientRect();
  const left = `${Math.max(at.right - 190, 8)}px`;
  if (at.bottom + MENU_ROOM_PX <= window.innerHeight) {
    return { top: `${at.bottom + 4}px`, bottom: "auto", left };
  }
  return { top: "auto", bottom: `${window.innerHeight - at.top + 4}px`, left };
}

const noTarget = (): RemovalTarget | null => null;
const noItems = (): RemovalItem[] | null => null;
const noOutcome = (): Outcome | null => null;
const noTicks = (): Ticks => ({});

/** The container that could not be read, or "": in doubt nothing is removed. */
const unreadText = ({ container }: { container?: string }) =>
  container === undefined ? "" : `Could not read container ${container}.`;

/** What the dialog says instead of a plan. */
function planNotice(reply: RemovalPlanReply): string {
  switch (reply.state) {
    case "ready":
      return "";
    case "no-container":
      return "This container was removed.";
    case "no-object":
      return "It is already removed.";
    case "no-engine":
      return "This engine is no longer here.";
    case "off":
      return "The containers view is off.";
    case "not-read":
      return unreadText(reply.failure) || stateText(reply.failure);
    default:
      // A state of a newer peer.
      return UNREAD;
  }
}

/** Why a verb was not done: `null` when the reply says what became of each item. */
function refusal(reply: RemovalReply): string | null {
  if (!WBFail.isError(reply)) return null;
  // A peer that gave no answer may still do it: that is no "could not".
  const unknown = WBFail.codeOf(reply) === "containers-result-unknown";
  if (unknown) return WBFail.cause(reply, FAILED);
  return [WBFail.failed(reply, FAILED), unreadText(reply)].join(" ").trim();
}

/** What a dialog showed when its removal began. */
type Sent = { items: RemovalItem[]; ticks: Ticks };
/** Why the daemon did nothing, or what became of each item. */
type Answer = { cause: string | null; outcome: Outcome | null; engineText: string };
type Ended = Sent & { answer: Answer };
type Dialog = {
  removalOpen: boolean;
  target: RemovalTarget | null;
  items: RemovalItem[] | null;
  ticks: Ticks;
  running: boolean;
  outcome: Outcome | null;
  failure: string;
  engineText: string;
};

const NO_ANSWER_YET: Answer = { cause: null, outcome: null, engineText: "" };

const askedOf = (dialog: Dialog) => {
  const { target, items, ticks } = dialog;
  return target === null || items === null ? null : { target, items, ticks };
};

function answerOf(items: RemovalItem[], reply: RemovalReply | null): Answer {
  const cause = reply === null ? NO_ANSWER : refusal(reply);
  const outcome = reply === null || cause !== null ? null : outcomeOf(items, reply);
  return { cause, outcome, engineText: reply?.engine_text ?? "" };
}

export function wbContainersRemoval() {
  // Only the plan that was asked last is shown, and none under a dialog that opened later.
  let asked = 0;
  // The button of the menu.
  let opener: HTMLElement | null = null;
  // The removals that run, by target: what each dialog showed.
  const runs = new Map<string, Sent>();
  // The removals that ended with their dialog closed and that left something, by target.
  const ended = new Map<string, Ended>();
  return component([], {
    removalOpen: false,
    target: noTarget(),
    /** The plan of the daemon, or `null` while it is read and when there is none. */
    items: noItems(),
    ticks: noTicks(),
    severalFolders: false,
    notice: "",
    running: false,
    /** What was kept of the last removal of this target. */
    outcome: noOutcome(),
    /** Why the verb was not done. */
    failure: "",
    engineText: "",
    menu: { open: false, label: "", place: noPlace(), target: noTarget() },
    more: drawMoreDetail,

    openMenu(this: AlpineMagics & Menued, { target, anchor }: MenuAsk) {
      sendWindow(window, "workbench:menus-close");
      // Not every browser gives a button the focus at a click, and it gets the focus back.
      anchor.focus();
      opener = anchor;
      const label = target.kind === "project" ? "Remove project…" : "Remove…";
      this.menu = { open: true, label, place: placeUnder(anchor), target };
      void this.$nextTick(() => this.$refs["removalMenuItem"]?.focus());
    },
    closeMenu() {
      this.menu.open = false;
    },
    menuPlace() {
      return this.menu.place;
    },
    chooseRemove() {
      this.closeMenu();
      // The dialog gives the focus back to what had it.
      opener?.focus();
      if (this.menu.target !== null) this.openDialog(this.menu.target);
    },
    openDialog(this: AlpineMagics & Dialog & Opening, target: RemovalTarget) {
      asked += 1;
      const key = keyOfTarget(target);
      const last = ended.get(key);
      ended.delete(key);
      const sent = runs.get(key) ?? last;
      this.target = target;
      this.items = sent?.items ?? null;
      this.ticks = sent?.ticks ?? {};
      this.running = runs.has(key);
      this.show(last?.answer ?? NO_ANSWER_YET);
      this.notice = "";
      this.severalFolders = false;
      this.removalOpen = true;
      // Enter on Cancel removes nothing.
      void this.$nextTick(() => this.$refs["removalCancel"]?.focus());
      if (sent === undefined) void this.readPlan(target);
    },
    show(this: Dialog, { cause, outcome, engineText }: Answer) {
      this.failure = cause ?? "";
      this.engineText = engineText;
      this.outcome = outcome;
    },
    /** A new plan, for a new confirmation. */
    readAgain(this: AlpineMagics & Dialog & Opening & { openDialog(target: RemovalTarget): void }) {
      if (this.target !== null) this.openDialog(this.target);
    },
    async readPlan(target: RemovalTarget) {
      asked += 1;
      const turn = asked;
      this.notice = "Reading what would be removed…";
      try {
        const query = { ...queryOf(target), target: target.kind };
        const res = await apiFetch("GET /api/containers/removal?target", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await res.json();
        if (turn !== asked) return;
        this.items = reply.state === "ready" ? reply.items : null;
        this.severalFolders = reply.state === "ready" && (reply.several_folders ?? false);
        this.notice = planNotice(reply);
        this.engineText = "failure" in reply ? (reply.failure.engine_text ?? "") : "";
      } catch {
        if (turn === asked) this.notice = UNREAD;
      }
    },
    close() {
      this.removalOpen = false;
    },
    title() {
      if (this.target === null) return "";
      return `Remove ${TITLES[this.target.kind].one}${this.target.name}`;
    },
    place() {
      return this.target?.place ?? "";
    },
    lead() {
      return this.target === null ? "" : TITLES[this.target.kind].lead;
    },
    planShown() {
      return this.items !== null && this.outcome === null;
    },
    rows(this: Dialog): Row[] {
      const asking = askedOf(this);
      return asking === null ? [] : rowsOf(asking).plain;
    },
    dataRows(this: Dialog): Row[] {
      const asking = askedOf(this);
      return asking === null ? [] : rowsOf(asking).data;
    },
    /** The ticks are what the operator confirmed, as soon as the removal is asked. */
    rowOff(row: Row) {
      return row.locked || this.running || this.failure !== "";
    },
    toggle(row: Row) {
      if (this.rowOff(row)) return;
      this.ticks = { ...this.ticks, [row.key]: !row.ticked };
    },
    summary(this: Dialog) {
      const asking = askedOf(this);
      const isDone = this.outcome !== null || this.failure !== "";
      return asking === null || isDone ? "" : summaryText(asking);
    },
    refused(this: Dialog) {
      const asking = askedOf(this);
      return asking === null ? "" : refusalText(asking);
    },
    againShown() {
      return this.failure !== "";
    },
    confirmLabel() {
      if (this.running) return "Removing…";
      return this.target === null ? "Remove" : TITLES[this.target.kind].verb;
    },
    confirmShown() {
      return this.outcome === null && this.failure === "";
    },
    confirmOff(this: Dialog) {
      const asking = askedOf(this);
      return this.running || asking === null || !canConfirm(asking);
    },
    cancelLabel() {
      return this.running || !this.confirmShown() ? "Close" : "Cancel";
    },
    footNote() {
      return this.running
        ? "Closing does not stop the removal."
        : "The audit log records each removal.";
    },
    gone() {
      return this.outcome?.gone ?? "";
    },
    kept() {
      return this.outcome?.kept ?? [];
    },
    unknown() {
      return this.outcome?.unknown ?? [];
    },
    lost() {
      return this.outcome?.lost ?? [];
    },
    unchecked() {
      return this.outcome?.unchecked ?? "";
    },
    async confirm(this: AlpineMagics & Dialog & Confirming) {
      const asking = askedOf(this);
      if (asking === null || !canConfirm(asking)) return;
      const { target, items, ticks } = asking;
      const key = keyOfTarget(target);
      // A second click sends nothing.
      if (runs.has(key)) return;
      runs.set(key, { items, ticks });
      this.running = true;
      const { daemon, engine, id } = target;
      const payload = { daemon, engine, target: id, items: verbItems(asking) };
      let reply: RemovalReply | null = null;
      try {
        reply = await window.WBDaemon.observe(VERBS[target.kind], payload);
      } catch {
        reply = null;
      }
      runs.delete(key);
      // The numbers of the header and the lists of the objects are read again.
      sendWindow(window, "workbench:containers-operated");
      this.take(target, { items, ticks }, reply);
    },
    /** Show what became of the removal of `target`, or say it in a toast. */
    take(
      this: AlpineMagics & Dialog & { show(answer: Answer): void },
      target: RemovalTarget,
      sent: Sent,
      reply: RemovalReply | null,
    ) {
      const answer = answerOf(sent.items, reply);
      const { cause, outcome } = answer;
      const isAllGone = cause === null && outcome === null;
      const key = keyOfTarget(target);
      const shown = this.target !== null && keyOfTarget(this.target) === key;
      if (shown) this.running = false;
      if (!shown || !this.removalOpen) {
        if (!isAllGone) ended.set(key, { ...sent, answer });
        this.$store.modals.toast(endText(target.name, cause, outcome));
        return;
      }
      this.show(answer);
      this.removalOpen = !isAllGone;
      // The button that had the focus is gone.
      if (!isAllGone) void this.$nextTick(() => this.$refs["removalCancel"]?.focus());
    },
  });
}

type Menued = {
  menu: { open: boolean; label: string; place: Place; target: RemovalTarget | null };
};
type Opening = {
  notice: string;
  severalFolders: boolean;
  show(answer: Answer): void;
  readPlan(target: RemovalTarget): Promise<void>;
};
type Confirming = {
  take(target: RemovalTarget, sent: Sent, reply: RemovalReply | null): void;
};
