/* ---------------------------------------------------------------------------
   The Update button of a host row, and how its update goes on: the Alpine store
   `hostUpdates`. The daemon owns the update job (`GET /api/updates`) and does
   the work: the page shows the job, sends the answer to its question, and can be
   closed at any time.

   The store reads the job again on `workbench:updates-reread`, which the store
   `connection` sends on an `updates.dirty` push. The rows of the Hosts dialog
   (`wb-hosts-dialog.part.html`) read it with the `h` of their `x-for`.

   `main.ts` registers it as `hostUpdates`.
   --------------------------------------------------------------------------- */
import type { FleetPeer } from "./wb-fleet.ts";
import { apiFetch } from "./wb-api.ts";
import { WBFail } from "./wb-fail.ts";
import { sentence } from "./wb-hosts-progress.ts";
import { devWarn } from "./wb-log.ts";
import { questionForAll, textOfAll, updatedByAll } from "./wb-host-updates-all.ts";

export type UpdatePhase =
  | "waiting"
  | "preparing"
  | "asking"
  | "agreed"
  | "changing"
  | "refused"
  | "done"
  | "failed"
  | "cancelled"
  | "skipped";

export type HostUpdate = {
  daemon_id: string;
  name: string;
  phase: UpdatePhase;
  from: string | null;
  to: string | null;
  informs: string[];
  /** What the update ends on the host; `null` when it ends nothing. */
  asks: string | null;
  note: string | null;
  why: string | null;
  /** The technical cause of `why`. */
  detail: string | null;
};

export type UpdateJob = {
  id: string;
  /** Update all: a host with a question is skipped. */
  all: boolean;
  /** This computer, when it is on the list. */
  this: { phase: UpdatePhase; why: string | null } | null;
  active: boolean;
  stop: boolean;
  /** Why the whole job ended before its hosts did. */
  ended: string | null;
  hosts: HostUpdate[];
};

export type UpdatesReply = { job: UpdateJob | null };

function question(u: HostUpdate): string {
  const versions = `Update ${u.name} from ${u.from ?? ""} to ${u.to ?? ""}?`;
  return u.asks === null ? versions : `${versions} ${u.asks}.`;
}

function textOf(u: HostUpdate): string {
  switch (u.phase) {
    case "asking":
      return question(u);
    case "failed":
      return `${sentence(u.why)}.`;
    case "done":
      return "Updated.";
    case "refused":
    case "cancelled":
      return "";
    case "skipped":
      return u.asks === null
        ? `Skipped. ${sentence(u.why)}.`
        : "Skipped. Click Update on this host to answer.";
    case "waiting":
      return "Waiting.";
    case "preparing":
    case "agreed":
    case "changing":
      return u.note ?? `Connecting to ${u.name}.`;
    default: {
      const other: never = u.phase;
      return other;
    }
  }
}

// The job and how far it is. A refusal is about the step that the operator saw.
function stepOf(job: UpdateJob | null): string {
  if (!job) return "";
  const phases = job.hosts.map((u) => u.phase);
  return [job.id, String(job.stop), job.this?.phase ?? "", ...phases].join(" ");
}

// The place of a refusal that is about the whole list, where a host has its id.
const ALL = "all";

// How long the end of an update stays in the open dialog: time to read a failure and its cause.
export const END_MS = 15_000;

export type HostUpdatesStore = ReturnType<typeof hostUpdatesStore>;

export function hostUpdatesStore() {
  return {
    job: null as UpdateJob | null,
    // The host whose request was refused, and the reason.
    refused: { host: "", text: "" },
    // The operator reads the question of Update all.
    confirming: false,
    // The job that this page saw at work: only that one can say "Updated.".
    seen: "",
    // A click waits for its reply: a second one is the same request.
    sending: false,
    // The ended job that the operator had the time to read, also before a reload.
    readEnd: window.WBView.read()?.updateRead ?? "",
    _dialogOpen: false,
    _endTimer: null as number | null,
    _readSeq: 0,

    init() {
      window.addEventListener("workbench:updates-reread", () => {
        void this.read();
      });
      void this.read();
    },

    async read() {
      const seq = ++this._readSeq;
      try {
        const r = await apiFetch("GET /api/updates");
        if (!r.ok) return;
        const { job } = await r.json();
        // A later read has a newer state.
        if (seq !== this._readSeq) return;
        this.show(job);
      } catch (e) {
        devWarn("host updates:", e);
      }
    },
    show(job: UpdateJob | null) {
      const moved = stepOf(job) !== stepOf(this.job);
      if (moved) this.refused = { host: "", text: "" };
      const ended = this.job?.active === true && job?.active !== true;
      this.job = job;
      if (job?.active === true) this.seen = job.id;
      // The rows show the version that each host has now.
      if (ended) void window.Alpine.store("projects").loadRepos();
      if (moved) this.countEnd();
    },

    opened() {
      this._dialogOpen = true;
      this.countEnd();
    },
    // An end that was not shown for its whole time is there again at the next open.
    closed() {
      this._dialogOpen = false;
      this.countEnd();
    },
    countEnd() {
      if (this._endTimer !== null) window.clearTimeout(this._endTimer);
      this._endTimer = this._dialogOpen
        ? window.setTimeout(() => {
            this.leaveEnd();
          }, END_MS)
        : null;
    },
    leaveEnd() {
      // Nobody reads a page in the background, such as a locked phone.
      if (document.hidden) {
        this.countEnd();
        return;
      }
      this._endTimer = null;
      this.refused = { host: "", text: "" };
      if (this.job === null || this.job.active) return;
      this.readEnd = this.job.id;
      window.WBView.patch({ updateRead: this.job.id });
    },
    // The job, without an end that the operator read.
    shownJob(): UpdateJob | null {
      return this.job?.active !== true && this.job?.id === this.readEnd ? null : this.job;
    },

    updateOf(h: FleetPeer): HostUpdate | undefined {
      return this.shownJob()?.hosts.find((u) => u.daemon_id === h.daemon_id);
    },
    // Two versions that cannot be compared: the operator decides after the question.
    offered(h: FleetPeer) {
      return (h.update === "older" || h.update === "unknown") && this.job?.active !== true;
    },
    shown(h: FleetPeer) {
      return this.textFor(h) !== "";
    },
    textFor(h: FleetPeer) {
      if (this.refused.host === h.daemon_id) return this.refused.text;
      const update = this.updateOf(h);
      if (!update) return "";
      if (update.phase === "done" && this.seen !== this.job?.id) return "";
      return textOf(update);
    },
    detailFor(h: FleetPeer): string {
      const update = this.updateOf(h);
      const ended = update?.phase === "failed" || update?.phase === "skipped";
      return ended && this.refused.host !== h.daemon_id ? (update.detail ?? "") : "";
    },
    failed(h: FleetPeer) {
      return this.refused.host === h.daemon_id || this.updateOf(h)?.phase === "failed";
    },
    look(h: FleetPeer) {
      return this.failed(h) ? "side-error host-remove-error" : "run-help";
    },
    asks(h: FleetPeer) {
      return this.updateOf(h)?.phase === "asking";
    },
    informs(h: FleetPeer): string[] {
      return this.asks(h) ? (this.updateOf(h)?.informs ?? []) : [];
    },

    // Update all covers this computer too: a host gets the version that runs here.
    ownUpdate(): boolean {
      return window.Alpine.store("release").release.can_update;
    },
    allOffered(hosts: FleetPeer[]) {
      if (this.confirming || this.job?.active === true) return false;
      const sure = updatedByAll(hosts, this.ownUpdate()).filter((h) => h.update !== "unknown");
      return sure.length + Number(this.ownUpdate()) > 1;
    },
    allText(hosts: FleetPeer[]): string {
      if (this.refused.host === ALL) return this.refused.text;
      if (!this.confirming) return textOfAll(this.shownJob(), hosts);
      const consoles = window.Alpine.store("projects").localSessions().length;
      return questionForAll(updatedByAll(hosts, this.ownUpdate()), this.ownUpdate(), consoles);
    },
    allLook() {
      const failed = this.refused.host === ALL || this.shownJob()?.this?.phase === "failed";
      return failed ? "side-error host-remove-error" : "run-help";
    },
    async openAll() {
      this.refused = { host: "", text: "" };
      // The consoles as they are now, not as the last poll left them.
      await window.Alpine.store("projects").refreshLive();
      this.confirming = true;
    },
    closeAll() {
      this.confirming = false;
    },
    startAll(hosts: FleetPeer[]) {
      this.confirming = false;
      const own = this.ownUpdate();
      const ids = updatedByAll(hosts, own).map((h) => h.daemon_id);
      return this.send(ALL, "host.update", { hosts: ids, all: true, this: own });
    },
    // The question of one host has its own Cancel, as long as the host has a row.
    canStop(hosts: FleetPeer[]) {
      const active = this.job?.active === true && !this.job.stop;
      return active && !hosts.some((h) => this.asks(h));
    },
    stopAll() {
      return this.send(ALL, "host.update.stop", { job: this.job?.id ?? "" });
    },

    start(h: FleetPeer) {
      return this.send(h.daemon_id, "host.update", { hosts: [h.daemon_id] });
    },
    agree(h: FleetPeer) {
      return this.send(h.daemon_id, "host.update", { agree: this.job?.id ?? "" });
    },
    cancel(h: FleetPeer) {
      return this.send(h.daemon_id, "host.update.stop", { job: this.job?.id ?? "" });
    },
    async send(host: string, verb: string, payload: CommandPayload) {
      if (this.sending) return;
      this.sending = true;
      const refusal = await this.refusalOf(verb, payload);
      await this.read();
      this.refused = { host: refusal === "" ? "" : host, text: refusal };
      this.countEnd();
      this.sending = false;
    },
    async refusalOf(verb: string, payload: CommandPayload): Promise<string> {
      const fallback = "Could not update the host: the daemon did not answer.";
      try {
        const reply = await window.WBDaemon.observe(verb, payload);
        return WBFail.isError(reply) ? WBFail.failed(reply, fallback) : "";
      } catch (e) {
        devWarn("host update:", e);
        return fallback;
      }
    },
  };
}
