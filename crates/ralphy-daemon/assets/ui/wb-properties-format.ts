/* ---------------------------------------------------------------------------
   The words of the Properties dialog, as pure functions: a size, a time, the
   type of a file, and the two rows that a folder's size fills. No `this`, no
   DOM, no socket, so each rule has one test.
   --------------------------------------------------------------------------- */

import { count, formatBytes } from "./wb-number.ts";
import { fullTime } from "./wb-time.ts";

/** What `file.stat` says of the type of a file. */
export type StatType = NonNullable<ReplyOf<"file.stat">["type"]>;

/** The counts of one `tree.size` reply. */
export type SizeReply = ReplyOf<"tree.size">;

/** The line for a time the system may not keep. */
export function modifiedText(ms: number | undefined) {
  return ms === undefined ? "Unknown" : fullTime(ms);
}

/** The line for a fact that is a yes or a no. */
export function yesNo(fact: boolean | undefined) {
  return fact === true ? "Yes" : "No";
}

/** The line for the type of a file. */
export function typeText(type: StatType | undefined) {
  return type ? typeLabel(type) : "Unknown";
}

/** What the file is, as the workbench would open it. */
export function typeLabel(type: StatType) {
  switch (type.class) {
    case "text":
      return `Text · ${type.encoding ?? "unknown encoding"}${type.bom === true ? " with BOM" : ""}`;
    case "image":
      return `Image · ${(type.image ?? "").toUpperCase()}`;
    case "binary":
      return "Binary";
    case "too_large":
      return "Too large to open in the ADE";
    default: {
      const unknown: never = type.class;
      return unknown;
    }
  }
}

const plural = (n: number, one: string, many: string) => `${count(n)} ${n === 1 ? one : many}`;

/** The size of a folder: a lower bound, marked `≥`, when the walk stopped early. */
export function folderSize(reply: SizeReply) {
  return `${reply.truncated === true ? "≥ " : ""}${formatBytes(reply.bytes ?? 0)}`;
}

/** What a folder holds: `3 files, 1 folder`. */
export function folderContents(reply: SizeReply) {
  return (
    `${plural(reply.files ?? 0, "file", "files")}, ` + plural(reply.dirs ?? 0, "folder", "folders")
  );
}
