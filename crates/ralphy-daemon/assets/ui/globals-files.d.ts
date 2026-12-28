// The ambient types of a file that a pane opens or reopens. The page instances,
// the event maps and the daemon replies are in `globals.d.ts`.

/** A file a pane can reopen anywhere, a tab or a detached popup, with its
 * current content (`descOf` in `wb-file-viewer.ts`). */
type FileDescriptor = {
  project: string;
  label: string;
  path: string;
  ftype: string;
  content: string;
  checkout: string | null;
  encoding?: string;
  bom: boolean;
};

/** A repo file a rendered markdown link asks to open. `as: "bytes"`: the file
 * is not a note, and opens as a file. */
type OpenRequest = {
  project: string | null;
  path: string;
  checkout: string | null;
  fragment?: string | undefined;
  as?: "bytes";
};
