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

type UpdatePhase =
  | "waiting"
  | "preparing"
  | "asking"
  | "agreed"
  | "changing"
  | "refused"
  | "done"
  | "failed"
  | "cancelled";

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
};

type UpdateJob = {
  id: string;
  active: boolean;
  stop: boolean;
  /** Why the whole job ended before its hosts did. */
  ended: string | null;
  hosts: HostUpdate[];
};

export type UpdatesReply = { job: UpdateJob | null };

// The question of a host that loses nothing names only the versions. It starts with the name
// of the host, which keeps its case.
function question(u: HostUpdate): string {
  const asks = u.asks ?? `${u.name} changes from Ralphy ${u.from ?? ""} to ${u.to ?? ""}`;
  return `${asks}.`;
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
    case "waiting":
    case "preparing":
    case "agreed":
    case "changing":
      return u.note ?? "Connecting to the host.";
    default: {
      const other: never = u.phase;
      return other;
    }
  }
}

export type HostUpdatesStore = ReturnType<typeof hostUpdatesStore>;

export function hostUpdatesStore() {
  return {
    job: null as UpdateJob | null,
    // The host whose request was refused, and the reason.
    refused: { host: "", text: "" },
    // The job that this page saw at work: only that one can say "Updated.".
    seen: "",

    init() {
      window.addEventListener("workbench:updates-reread", () => {
        void this.read();
      });
      void this.read();
    },

    async read() {
      try {
        const r = await apiFetch("GET /api/updates");
        if (!r.ok) return;
        const { job } = await r.json();
        const ended = this.job?.active === true && job?.active !== true;
        this.job = job;
        if (job?.active === true) this.seen = job.id;
        // The rows show the version that each host has now.
        if (ended) void window.Alpine.store("projects").loadRepos();
      } catch (e) {
        devWarn("host updates:", e);
      }
    },

    updateOf(h: FleetPeer): HostUpdate | undefined {
      return this.job?.hosts.find((u) => u.daemon_id === h.daemon_id);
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

    start(h: FleetPeer) {
      return this.send(h, "host.update", { hosts: [h.daemon_id] });
    },
    agree(h: FleetPeer) {
      return this.send(h, "host.update", { agree: this.job?.id ?? "" });
    },
    cancel(h: FleetPeer) {
      return this.send(h, "host.update.stop", { job: this.job?.id ?? "" });
    },
    async send(h: FleetPeer, verb: string, payload: CommandPayload) {
      const fallback = "Could not update the host: the daemon did not answer.";
      this.refused = { host: "", text: "" };
      try {
        const reply = await window.WBDaemon.observe(verb, payload);
        if (WBFail.isError(reply)) {
          this.refused = { host: h.daemon_id, text: WBFail.failed(reply, fallback) };
        }
      } catch (e) {
        devWarn("host update:", e);
        this.refused = { host: h.daemon_id, text: fallback };
      }
      await this.read();
    },
  };
}
