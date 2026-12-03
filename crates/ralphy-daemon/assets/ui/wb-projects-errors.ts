/** Display the independent project and peer read failures once per reason. */
import { WBFail } from "./wb-fail.ts";
import type { ReadState } from "./wb-shell-types.d.ts";
import type { Read } from "./wb-fail.ts";

export function projectReadNotices(
  repos: ReadState,
  fleet: ReadState,
  fmt: (ms: number) => string,
): string[] {
  const projects = repos && !repos.current ? repos : null;
  const peers = fleet && !fleet.current ? fleet : null;
  if (projects && peers && projects.error === peers.error) {
    return [combinedNotice(projects, peers, fmt)];
  }
  return [scopedNotice("Projects", projects, fmt), scopedNotice("Peers", peers, fmt)].filter(
    (notice) => notice !== "",
  );
}

function scopedNotice(scope: string, read: ReadState, fmt: (ms: number) => string): string {
  return read ? `${scope}: ${WBFail.notCurrent(read, fmt)}` : "";
}

function combinedNotice(projects: Read, peers: Read, fmt: (ms: number) => string): string {
  if (projects.goodAt === peers.goodAt) {
    return scopedNotice("Projects and peers", projects, fmt);
  }
  const reason = WBFail.notCurrent({ ...projects, goodAt: 0 }, fmt);
  return (
    `Projects and peers: ${reason}. ` +
    `Projects: ${lastRead(projects, fmt)}; peers: ${lastRead(peers, fmt)}.`
  );
}

function lastRead(read: Read, fmt: (ms: number) => string): string {
  return read.goodAt ? `last read at ${fmt(read.goodAt)}` : "no successful read yet";
}
