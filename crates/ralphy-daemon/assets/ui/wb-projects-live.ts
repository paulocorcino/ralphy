/* ---------------------------------------------------------------------------
   The local rows and the open project after a read of `/api/repos`, and the
   live dots of the projects after a read of `/api/sessions`.
   --------------------------------------------------------------------------- */

import type { RepoRow } from "./wb-api.ts";
import { WBProject } from "./wb-project.ts";
import type { Project } from "./wb-project.ts";
import { WBFleet } from "./wb-fleet.ts";
import { carriedDaemonName, carriedEnv, carriedState } from "./wb-projects-fleet.ts";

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

// Whether a row holds the last facts of a slow repo, and when they were read.
function freshness(x: RepoRow): Pick<Project, "current" | "readAt"> {
  const current = x.current ?? true;
  if (x.read_at === undefined || x.read_at === null || x.read_at === "") return { current };
  return { current, readAt: x.read_at };
}

// The local rows of a `/api/repos` read; `projects` is the list it replaces.
export function localRows(repos: RepoRow[], projects: Project[]): Project[] {
  // The rows this read replaces: their live dot and their environment
  // stay until `refreshLive` and `loadFleet` answer, and the peer rows
  // stay until the fleet read replaces them.
  const before = new Map(projects.filter((p) => (p.daemon ?? "") === "").map((p) => [p.slug, p]));
  return repos.map((x) => {
    const prev = before.get(x.id);
    return {
      slug: x.id,
      // What the operator calls the project; the SLUG stays the identity
      // (ADR-0008 D7), and for a remoteless repo it is a hash key.
      name: x.name || x.id,
      project: x.project,
      // The on-disk path: the tooltip of a remoteless repo shows it.
      path: x.path || "",
      // The ABSOLUTE native root (#362), distinct from `path` (git's
      // forward-slashed `--show-toplevel` that peers parse).
      root: x.root ?? "",
      branch: x.branch ?? "",
      branches: x.branch !== null && x.branch !== "" ? [x.branch] : [],
      // `{kind:"branch",name}` or `{kind:"detached",sha}`; `null` when
      // the daemon has no answer or is older than this field.
      head: x.head ?? null,
      // `remote` is the github|local classification the dot binds to; the
      // raw origin url rides in `remoteUrl` for `githubUrl()`.
      dirty: x.dirty,
      ...freshness(x),
      state: carriedState(x.reachable, prev),
      env: carriedEnv(prev),
      daemonName: carriedDaemonName(prev),
      remote: WBProject.isGitHubRemote(x.remote) ? "github" : "local",
      remoteUrl: x.remote ?? "",
      tree: [],
    };
  });
}
