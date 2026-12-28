/* ---------------------------------------------------------------------------
   The removal of a container, a compose project or an image (ADR-0105 D10, D16;
   ADR-0073 D2): the "⋯" menu and its dialog.

   `wbContainersRemoval` hears `workbench:containers-menu` and `-remove`. The dialog
   shows the plan that the daemon gave when it opened and sends back what is ticked
   there; it never reads the plan again while it is open. A removal that runs goes on
   when the dialog closes, and its end is then a toast.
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

const noTarget = (): RemovalTarget | null => null;
const noItems = (): RemovalItem[] | null => null;
const noOutcome = (): Outcome | null => null;
const noTicks = (): Ticks => ({});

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
      return stateText(reply.failure);
    default: {
      const unknown: never = reply;
      return String(unknown);
    }
  }
}

/** Why a verb was not done: `null` when the reply says what became of each item. */
function refusal(reply: RemovalReply): string | null {
  if (!WBFail.isError(reply)) return null;
  // A peer that gave no answer may still do it: that is no "could not".
  const unknown = WBFail.codeOf(reply) === "containers-result-unknown";
  return unknown ? WBFail.cause(reply, FAILED) : WBFail.failed(reply, FAILED);
}

type Sent = { items: RemovalItem[]; ticks: Ticks };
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

const askedOf = (dialog: Dialog) => {
  const { target, items, ticks } = dialog;
  return target === null || items === null ? null : { target, items, ticks };
};

/** Why the daemon did nothing, or what became of each item. */
function answerOf(items: RemovalItem[], reply: RemovalReply | null) {
  const cause = reply === null ? NO_ANSWER : refusal(reply);
  const outcome = reply === null || cause !== null ? null : outcomeOf(items, reply);
  return { cause, outcome, engineText: reply?.engine_text ?? "" };
}

export function wbContainersRemoval() {
  // Only the plan that was asked last is shown.
  let asked = 0;
  // The removals that run, by target: what each dialog showed.
  const runs = new Map<string, Sent>();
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
    menu: { open: false, label: "", place: { top: "0px", left: "0px" }, target: noTarget() },
    more: drawMoreDetail,

    openMenu({ target, anchor }: { target: RemovalTarget; anchor: HTMLElement }) {
      sendWindow(window, "workbench:menus-close");
      const at = anchor.getBoundingClientRect();
      const label = target.kind === "project" ? "Remove project…" : "Remove…";
      const place = { top: `${at.bottom + 4}px`, left: `${Math.max(at.right - 190, 8)}px` };
      this.menu = { open: true, label, place, target };
    },
    closeMenu() {
      this.menu.open = false;
    },
    menuPlace() {
      return this.menu.place;
    },
    chooseRemove() {
      this.closeMenu();
      if (this.menu.target !== null) this.openDialog(this.menu.target);
    },
    openDialog(this: AlpineMagics & Dialog & Opening, target: RemovalTarget) {
      const sent = runs.get(keyOfTarget(target));
      this.target = target;
      this.items = sent?.items ?? null;
      this.ticks = sent?.ticks ?? {};
      this.running = sent !== undefined;
      this.outcome = null;
      this.failure = "";
      this.engineText = "";
      this.notice = "";
      this.severalFolders = false;
      this.removalOpen = true;
      // Enter on Cancel removes nothing.
      void this.$nextTick(() => this.$refs["removalCancel"]?.focus());
      if (sent === undefined) void this.readPlan(target);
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
    toggle(row: Row) {
      this.ticks = { ...this.ticks, [row.key]: !row.ticked };
    },
    summary(this: Dialog) {
      const asking = askedOf(this);
      return asking === null ? "" : summaryText(asking);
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
      this.take(target, items, reply);
    },
    /** Show what became of the removal of `target`, or say it in a toast. */
    take(
      this: AlpineMagics & Dialog,
      target: RemovalTarget,
      items: RemovalItem[],
      reply: RemovalReply | null,
    ) {
      const { cause, outcome, engineText } = answerOf(items, reply);
      const shown = this.target !== null && keyOfTarget(this.target) === keyOfTarget(target);
      if (shown) this.running = false;
      if (!shown || !this.removalOpen) {
        this.$store.modals.toast(cause ?? endText(target.name, outcome));
        return;
      }
      this.failure = cause ?? "";
      this.engineText = engineText;
      this.outcome = outcome;
      if (cause === null && outcome === null) this.removalOpen = false;
    },
  });
}

type Opening = {
  notice: string;
  severalFolders: boolean;
  readPlan(target: RemovalTarget): Promise<void>;
};
type Confirming = {
  take(target: RemovalTarget, items: RemovalItem[], reply: RemovalReply | null): void;
};
