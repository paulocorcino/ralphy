/* ---------------------------------------------------------------------------
   The removal of a container, a compose project, an image, a volume or a network
   (ADR-0105 D10, D16; ADR-0073 D2): its dialog.

   `wbContainersRemoval` hears `workbench:containers-remove`. The dialog
   shows the plan that the daemon gave when it opened and sends back what is ticked
   there; only "Read again", after a failure, reads a new one. A removal that runs goes
   on when the dialog closes: its end is then a toast, and the dialog shows it once more
   when it opens for the same target. A daemon that says so in `removes` runs a removal of a
   container itself: the dialog closes when it begins, and `wb-containers-removing.ts` tells
   the rest and asks this dialog to show what it left.
   `wb-containers-removal-view.ts` writes what the dialog shows.

   `main.ts` registers it as `wbContainersRemoval` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { queryOf } from "./wb-containers-facts.ts";
import { boxLines, foldRows, toggled } from "./wb-containers-removal-fold.ts";
import type { Line } from "./wb-containers-removal-fold.ts";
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
import type { Outcome, RemovalTarget, TargetKind, Ticks } from "./wb-containers-removal-view.ts";
import type {
  RemovalItem,
  RemovalPlanReply,
  RemovalReply,
  RemovalStarted,
} from "./wb-containers-removal-wire.d.ts";
import { engineIn } from "./wb-containers-hosts.ts";
import type { TickKind } from "./wb-containers-hosts.ts";
import type { LeftLine } from "./wb-containers-removing-view.ts";
import { stateText } from "./wb-containers-view.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

const TITLES: Record<TargetKind, { one: string; verb: string; lead: string }> = {
  container: { one: "", verb: "Remove", lead: "A running container is stopped first." },
  containers: { one: "", verb: "Remove", lead: "Running containers are stopped first." },
  project: {
    one: "project ",
    verb: "Remove project",
    lead: "Running containers are stopped first.",
  },
  image: { one: "image ", verb: "Remove", lead: "Every tag of the image goes with it." },
  volumes: { one: "", verb: "Remove", lead: "" },
  networks: { one: "", verb: "Remove", lead: "" },
};

const UNREAD = "Could not read what would be removed.";
const FAILED = "Could not remove it.";
const NO_ANSWER = "No answer came, so it may be gone.";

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
  daemons: DaemonContainers[];
  isResult: boolean;
  target: RemovalTarget | null;
  items: RemovalItem[] | null;
  ticks: Ticks;
  open: Record<string, boolean>;
  running: boolean;
  outcome: Outcome | null;
  failure: string;
  engineText: string;
};

const NO_ANSWER_YET: Answer = { cause: null, outcome: null, engineText: "" };

const askedOf = (dialog: Dialog) => {
  const { target, items, ticks } = dialog;
  return target === null || items === null ? null : { target, items, ticks, now: Date.now() };
};

function answerOf(items: RemovalItem[], reply: RemovalReply | null): Answer {
  const cause = reply === null ? NO_ANSWER : refusal(reply);
  const outcome = reply === null || cause !== null ? null : outcomeOf(items, reply);
  return { cause, outcome, engineText: reply?.engine_text ?? "" };
}

/** The daemon of a container may remove it by itself; an older one answers at the end. */
function verbOf(daemons: DaemonContainers[], target: RemovalTarget) {
  const isOwned = engineIn(daemons, target)?.removes?.includes("containers") === true;
  return target.kind === "container" && isOwned ? "engine.containers.remove" : VERBS[target.kind];
}

export function wbContainersRemoval() {
  // Only the plan that was asked last is shown, and none under a dialog that opened later.
  let asked = 0;
  // The removals that run, by target: what each dialog showed.
  const runs = new Map<string, Sent>();
  // The removals that ended with their dialog closed and that left something, by target.
  const ended = new Map<string, Ended>();
  return component([], {
    removalOpen: false,
    /** The last list, which says what each daemon removes by itself. */
    daemons: [] as DaemonContainers[],
    /** Whether the dialog only shows what a removal left. */
    isResult: false,
    target: noTarget(),
    /** The plan of the daemon, or `null` while it is read and when there is none. */
    items: noItems(),
    ticks: noTicks(),
    /** The kinds whose objects each have a line, by the key of their line. */
    open: emptyRecord<boolean>(),
    severalFolders: false,
    notice: "",
    running: false,
    /** What was kept of the last removal of this target. */
    outcome: noOutcome(),
    /** Why the verb was not done. */
    failure: "",
    engineText: "",
    more: drawMoreDetail,

    listed({ daemons }: { daemons: DaemonContainers[] }) {
      this.daemons = daemons;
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
      this.isResult = false;
      this.open = {};
      this.front();
      if (sent === undefined) void this.readPlan(target);
    },
    front(this: AlpineMagics & Dialog & Opening) {
      this.notice = "";
      this.severalFolders = false;
      this.removalOpen = true;
      // Enter on Cancel removes nothing.
      void this.$nextTick(() => this.$refs["removalCancel"]?.focus());
    },
    openResult(this: AlpineMagics & Dialog & Opening, { place, items, reply, ...at }: LeftLine) {
      // A plan that is still read is for another dialog.
      asked += 1;
      const { daemon, engine, number: id } = at;
      this.target = { kind: "container", daemon, engine, id, name: "", place };
      this.items = items;
      this.ticks = {};
      this.running = false;
      this.isResult = true;
      this.show(answerOf(items, reply));
      this.front();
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
      if (this.isResult) return "What the removal left";
      return `Remove ${TITLES[this.target.kind].one}${this.target.name}`;
    },
    place() {
      return this.target?.place ?? "";
    },
    lead() {
      return this.target === null ? "" : (this.target.lead ?? TITLES[this.target.kind].lead);
    },
    planShown() {
      return this.items !== null && this.outcome === null;
    },
    rows(this: Dialog): Line[] {
      const asking = askedOf(this);
      return asking === null ? [] : foldRows(rowsOf(asking).plain, this.open);
    },
    dataRows(this: Dialog): Line[] {
      const asking = askedOf(this);
      return asking === null ? [] : boxLines(rowsOf(asking).data, this.open);
    },
    dataTitle() {
      if (this.target?.kind !== "volumes") return "Named volumes";
      return this.target.id.includes(",") ? "Volumes" : "Volume";
    },
    /** No attribute gives a checkbox its third state. */
    drawBox(box: HTMLInputElement, { partly }: Line) {
      box.indeterminate = partly;
    },
    unfold({ key }: Line) {
      this.open = { ...this.open, [key]: this.open[key] !== true };
    },
    /** The ticks are what the operator confirmed, as soon as the removal is asked. */
    rowOff(row: Line) {
      return row.locked || this.running || this.failure !== "";
    },
    toggle(row: Line) {
      if (this.rowOff(row)) return;
      this.ticks = toggled(row, this.ticks);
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
      const verb = verbOf(this.daemons, target);
      let reply: RemovalStarted | null = null;
      try {
        reply = await window.WBDaemon.observe(verb, payload);
      } catch {
        reply = null;
      }
      runs.delete(key);
      if (reply?.started !== undefined) {
        this.begun(target, reply.started);
        return;
      }
      // The numbers of the header and the lists of the objects are read again.
      sendWindow(window, "workbench:containers-operated");
      this.take(target, { items, ticks }, reply);
    },
    /** The daemon removes `target` by itself. */
    begun(this: Dialog, target: RemovalTarget, number: string) {
      const { daemon, engine, kind, id } = target;
      const own: TickKind = kind === "volumes" || kind === "networks" ? kind : "containers";
      const begun = { daemon, engine, number, kind: own, ids: id.split(",") };
      sendWindow(window, "workbench:containers-removal-begun", begun);
      if (this.target === null || keyOfTarget(this.target) !== keyOfTarget(target)) return;
      this.running = false;
      this.removalOpen = false;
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

type Opening = {
  notice: string;
  severalFolders: boolean;
  front(): void;
  show(answer: Answer): void;
  readPlan(target: RemovalTarget): Promise<void>;
};
type Confirming = {
  begun(target: RemovalTarget, number: string): void;
  take(target: RemovalTarget, sent: Sent, reply: RemovalReply | null): void;
};
