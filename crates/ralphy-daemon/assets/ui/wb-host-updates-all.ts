/* ---------------------------------------------------------------------------
   What Update all covers and says (`wb-host-updates-store.ts` owns the state).
   The daemon does this computer first, then one host at a time.
   --------------------------------------------------------------------------- */
import type { FleetPeer } from "./wb-fleet.ts";
import type { UpdateJob } from "./wb-host-updates-store.ts";
import { sentence } from "./wb-hosts-progress.ts";

// With an update of this computer every host is behind the version it gets.
export function updatedByAll(hosts: FleetPeer[], own: boolean): FleetPeer[] {
  return hosts.filter((h) =>
    own ? h.update !== undefined : h.update === "older" || h.update === "unknown",
  );
}

export function questionForAll(hosts: FleetPeer[], own: boolean, consoles: number): string {
  const names = hosts.map((h) => h.name).join(", ");
  const rule = "A host that needs your answer is skipped.";
  if (!own) return `Update one host at a time: ${names}. ${rule}`;
  const closes = consoles === 1 ? "1 console closes" : `${consoles} consoles close`;
  const here = consoles === 0 ? "Ralphy restarts here" : `Ralphy restarts here and ${closes}`;
  const then = `Then each host with an older version: ${names}.`;
  return `Update this computer first: ${here}. ${then} ${rule}`;
}

// The line about the whole job; each host has its own line in its row.
export function textOfAll(job: UpdateJob | null, rows: FleetPeer[]): string {
  if (!job) return "";
  if (job.ended !== null) return `${sentence(job.ended)}.`;
  if (job.this?.phase === "failed") {
    return `This computer was not updated, so no host was changed. ${sentence(job.this.why)}.`;
  }
  if (!job.active) return "";
  return job.all ? progressOf(job) : withoutARow(job, rows);
}

// The host of the update was removed here, so no row shows it.
function withoutARow(job: UpdateJob, rows: FleetPeer[]): string {
  const removed = job.hosts.filter((u) => !rows.some((h) => h.daemon_id === u.daemon_id));
  return removed.map((u) => `The update of ${u.name} did not end.`).join(" ");
}

function progressOf(job: UpdateJob): string {
  if (job.this !== null && job.this.phase !== "done") {
    return "Updating this computer. Ralphy restarts when the new version is ready.";
  }
  return job.stop ? "Stopping after the host in progress." : "Updating one host at a time.";
}
