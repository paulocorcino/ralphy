/* ---------------------------------------------------------------------------
   The open project after a read of `/api/repos`, and the live dots of the
   projects after a read of `/api/sessions`.
   --------------------------------------------------------------------------- */

import type { RepoRow } from "./wb-api.ts";
import { WBProject } from "./wb-project.ts";
import type { Project } from "./wb-project.ts";
import { WBFleet } from "./wb-fleet.ts";

// The repo id to keep open: the same id when a local row still has it, or
// null when no row has it. An open peer ref is kept: the peer rows arrive
// with the fleet read.
export function openAfterRead(openSlug: string | null, repos: RepoRow[]): string | null {
  if (openSlug === null || WBFleet.isPeerRef(openSlug)) return openSlug;
  return repos.some((r) => r.id === openSlug) ? openSlug : null;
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
