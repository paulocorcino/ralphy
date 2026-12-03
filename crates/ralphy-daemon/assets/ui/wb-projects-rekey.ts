/* ---------------------------------------------------------------------------
   The open project after a read of `/api/repos`. A project with no remote is
   keyed by a hash of its path; when it gets a remote the daemon re-keys it,
   and the new row lists the old key in `former_slugs`.
   --------------------------------------------------------------------------- */

import type { RepoRow } from "./wb-api.ts";
import { WBProject } from "./wb-project.ts";
import type { Project } from "./wb-project.ts";
import { WBFleet } from "./wb-fleet.ts";

// The slug to keep open: the same slug when a local row still has it, the new
// slug of the row that was re-keyed from it, or null when no row has it. An
// open peer ref is kept: the peer rows arrive with the fleet read.
export function openAfterRead(openSlug: string | null, repos: RepoRow[]): string | null {
  if (openSlug === null || WBFleet.isPeerRef(openSlug)) return openSlug;
  if (repos.some((r) => r.slug === openSlug)) return openSlug;
  return repos.find((r) => r.former_slugs?.includes(openSlug) === true)?.slug ?? null;
}

// Follow an identified peer session, keeping the hosting daemon in its ref.
export function openAfterSessions(
  open: string | null,
  before: HostedSession[],
  sessions: HostedSession[],
) {
  const daemon = WBFleet.refDaemon(open);
  if (!daemon) return open;
  const refs = new Set<string>();
  for (const old of before.filter((row) => row.repo === open && row.daemon_id === daemon)) {
    const rows = sessions.filter(
      (row) =>
        row.daemon_id === daemon &&
        row.id === old.id &&
        ((old.record ?? "") === "" || row.record === old.record),
    );
    const row = rows.length === 1 ? rows[0] : null;
    if (row && WBFleet.refDaemon(row.repo) === daemon) refs.add(row.repo);
  }
  return refs.size === 1 ? ([...refs][0] ?? open) : open;
}

// Either asynchronous read may finish last; project dots always use the last sessions.
export function projectLive(projects: Project[], sessions: HostedSession[]) {
  for (const project of projects) {
    if (project.state === "offline") continue;
    const rows = sessions.filter((row) => row.repo === WBFleet.repoRef(project));
    const dot = WBProject.projectDotOf(rows);
    project.state = dot.state;
    project.dotDetail = dot.detail;
  }
}
