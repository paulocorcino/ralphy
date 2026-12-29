/* ---------------------------------------------------------------------------
   The Update button of a host row, and how its update goes on. The daemon owns
   the update job (`GET /api/updates`) and does the work: the page shows the job,
   sends the answer to its question, and can be closed at any time.

   `hostUpdates` is the Alpine component `wbHostUpdates` around the list of the
   Hosts dialog. It reads the job again on `workbench:updates-reread`, which the
   store `connection` sends on an `updates.dirty` push.

   `main.ts` registers it as `wbHostUpdates`.
   --------------------------------------------------------------------------- */
import type { FleetPeer } from "./wb-fleet.ts";
import { component } from "./wb-alpine.ts";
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
  reason: string | null;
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

// The question of a host that loses nothing names only the versions.
function question(u: HostUpdate): string {
  const asks = u.asks ?? `${u.name} changes from Ralphy ${u.from ?? ""} to ${u.to ?? ""}`;
  return `${sentence(asks)}.`;
}

function textOf(u: HostUpdate): string {
  switch (u.phase) {
    case "asking":
      return question(u);
    case "failed":
      return `${sentence(u.reason)}.`;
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

export function hostUpdates() {
  return component([], {
    job: null as UpdateJob | null,
    // The host whose request was refused, and the reason.
    refused: { host: "", text: "" },
    // The job that this page saw at work: only that one can say "Updated.".
    seen: "",

    init() {
      window.addEventListener("workbench:updates-reread", () => {
        void this.readUpdates();
      });
      void this.readUpdates();
    },

    async readUpdates() {
      try {
        const r = await apiFetch("GET /api/updates");
        if (!r.ok) return;
        const { job } = await r.json();
        const ended = this.job?.active === true && job?.active !== true;
        this.job = job;
        if (job?.active === true) this.seen = job.id;
        // The rows show the version that each host has now.
        if (ended) void this.$store.projects.loadRepos();
      } catch (e) {
        devWarn("host updates:", e);
      }
    },

    updateOf(h: FleetPeer): HostUpdate | undefined {
      return this.job?.hosts.find((u) => u.daemon_id === h.daemon_id);
    },
    // Two versions that cannot be compared: the operator decides after the question.
    canUpdateHost(h: FleetPeer) {
      return (h.update === "older" || h.update === "unknown") && this.job?.active !== true;
    },
    hostUpdateShown(h: FleetPeer) {
      return this.hostUpdateText(h) !== "";
    },
    hostUpdateText(h: FleetPeer) {
      if (this.refused.host === h.daemon_id) return this.refused.text;
      const update = this.updateOf(h);
      if (!update) return "";
      if (update.phase === "done" && this.seen !== this.job?.id) return "";
      return textOf(update);
    },
    hostUpdateFailed(h: FleetPeer) {
      return this.refused.host === h.daemon_id || this.updateOf(h)?.phase === "failed";
    },
    hostUpdateAsks(h: FleetPeer) {
      return this.updateOf(h)?.phase === "asking";
    },
    hostUpdateInforms(h: FleetPeer): string[] {
      return this.hostUpdateAsks(h) ? (this.updateOf(h)?.informs ?? []) : [];
    },

    startHostUpdate(h: FleetPeer) {
      return this.sendUpdate(h, "host.update", { hosts: [h.daemon_id] });
    },
    agreeToHostUpdate(h: FleetPeer) {
      return this.sendUpdate(h, "host.update", { agree: this.job?.id ?? "" });
    },
    refuseHostUpdate(h: FleetPeer) {
      return this.sendUpdate(h, "host.update.stop", { job: this.job?.id ?? "" });
    },
    async sendUpdate(h: FleetPeer, verb: string, payload: CommandPayload) {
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
      await this.readUpdates();
    },
  });
}
