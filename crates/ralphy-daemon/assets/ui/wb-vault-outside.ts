/* ---------------------------------------------------------------------------
   "Add a file", in the vault modal: the operator walks the folders of the
   computer the page is on and picks a file that is not in the checkout. The
   list looks and moves as the folder list of Add a project. With an empty
   vault, two lines say how to add a file of the project and of another
   folder. The daemon lists the folder (`dir.list` with `files`), and
   the file goes to the vault with its absolute path (`vault.add`, ADR-0092).

   The list is the one the Add a project dialog walks, so the path helpers
   are those of wb-add-project-path.ts. For a project on a peer, the list is
   of the peer's computer: the request names the project and its daemon, and
   the peer lists files only once the vault's password was given here.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBFail } from "./wb-fail.ts";
import { WBFleet } from "./wb-fleet.ts";
import { endsWithSep, lastName, parentText, sameName, withSep } from "./wb-add-project-path.ts";
import { isRecord } from "./wb-vault-view.ts";

/** A row of the list: the folder above, a folder, or a file. */
export type OutsideRow = { kind: "up" | "folder" | "file"; name: string; label: string };

/** A folder of the path above the list: its name and the path that lists it. */
export type Crumb = { name: string; path: string };

/** What one `dir.list` reply gives: the folder, its names, and how many names the list left out. */
type Listed = { dir: string; folders: string[]; files: string[]; left: number };

// The wait after a key, so a typed path sends one request.
const TYPING_MS = 150;

const nothing = (): Listed => ({ dir: "", folders: [], files: [], left: 0 });

const count = (value: unknown): number => (typeof value === "number" ? value : 0);

const names = (value: unknown): string[] =>
  Array.isArray(value) ? value.filter((name): name is string => typeof name === "string") : [];

function listedOf(reply: DaemonReply): Listed {
  const fields: Record<string, unknown> = isRecord(reply) ? reply : {};
  const dir = isRecord(fields["dir"]) ? fields["dir"]["path"] : "";
  const entries = Array.isArray(fields["entries"]) ? fields["entries"] : [];
  return {
    dir: typeof dir === "string" ? dir : "",
    folders: entries.flatMap((entry: unknown) => {
      const name = isRecord(entry) ? entry["name"] : null;
      return typeof name === "string" ? [name] : [];
    }),
    files: names(fields["files"]),
    left: count(fields["more"]) + count(fields["more_files"]),
  };
}

// The separator of a path the daemon answered.
const sepIn = (path: string) => (/^[A-Za-z]:|\\/u.test(path) ? "\\" : "/");

// The folder a path names, without its last separator.
const trimmed = (path: string) => path.replace(/[\\/]+$/u, "");

/** The folders from the root down to `dir`: `/home/me` is `/`, `home`, `me`. */
export function crumbsOf(dir: string): Crumb[] {
  if (dir === "") return [];
  const sep = sepIn(dir);
  let path = "";
  return trimmed(dir)
    .split(/[\\/]/u)
    .map((part) => {
      path += part + sep;
      return { name: part === "" ? sep : part, path };
    });
}

const ROW_ICONS: Record<OutsideRow["kind"], string> = {
  up: "arrow-up",
  folder: "folder",
  file: "file",
};

export function wbVaultOutside() {
  return component([], {
    // The picker is open: a folder list, a path field and the Add button.
    picking: false,
    // The path in the field: a folder with its last separator, or a file.
    text: "",
    listed: nothing(),
    error: "",
    // The number of the newest `dir.list` sent: an older reply is dropped.
    seq: 0,
    timer: undefined as number | undefined,
    // The row the Up and Down keys point at; -1 for none.
    active: -1,

    visible() {
      return this.$store.vault.state === "open" && this.$store.vault.viewed === null;
    },
    isIdle() {
      return !this.picking;
    },
    // The two ways to add a file, while the vault has none and the picker is closed.
    waysShown() {
      return !this.picking && this.$store.vault.entries.length === 0;
    },
    crumbs() {
      return crumbsOf(this.listed.dir);
    },
    async openCrumb(crumb: Crumb) {
      this.text = crumb.path;
      await this.list();
    },
    rowIcon(row: OutsideRow) {
      return ROW_ICONS[row.kind];
    },
    pathOf(row: OutsideRow) {
      return withSep(this.listed.dir, this.sep()) + row.name;
    },
    isAdded(row: OutsideRow) {
      return row.kind === "file" && this.$store.vault.entries.includes(this.pathOf(row));
    },
    rowMark(row: OutsideRow) {
      if (row.kind === "up") return "Up one folder";
      return this.isAdded(row) ? "Added" : "";
    },
    isActive(i: number) {
      return i === this.active;
    },
    rowClass(row: OutsideRow, i: number) {
      const chosen = row.kind === "file" && this.text === this.pathOf(row);
      return { active: this.isActive(i), chosen };
    },
    // Up and Down move the active row, inside the list.
    move(step: number) {
      const last = this.rows().length - 1;
      this.active = Math.min(last, Math.max(0, this.active + step));
    },
    down() {
      this.move(1);
    },
    up() {
      this.move(-1);
    },
    // Enter opens the active folder or adds the active file; with no active row, adds the path.
    enter() {
      const row = this.rows()[this.active];
      if (row === undefined) return this.add();
      return this.open(row);
    },
    async open(row: OutsideRow) {
      await this.pick(row);
      if (row.kind === "file") await this.add();
    },
    sep() {
      return sepIn(this.listed.dir || this.text);
    },
    // The folder above, the folders, then the files of the listed folder.
    rows(): OutsideRow[] {
      const { dir, folders, files } = this.listed;
      const sep = this.sep();
      const up = trimmed(dir) !== "" && parentText(trimmed(dir)) !== "";
      return [
        ...(up ? [{ kind: "up" as const, name: "..", label: ".." }] : []),
        ...folders.map((name) => ({ kind: "folder" as const, name, label: name + sep })),
        ...files.map((name) => ({ kind: "file" as const, name, label: name })),
      ];
    },
    hasMore() {
      return this.listed.left > 0;
    },
    moreText() {
      return `${this.listed.left} more not listed. Type to filter.`;
    },
    // The file the field names: its last name is a file of the listed folder.
    chosen() {
      if (this.text === "" || endsWithSep(this.text)) return "";
      const name = lastName(this.text);
      const same = (file: string) => sameName(file, name, this.sep());
      return this.listed.files.some(same) ? this.text : "";
    },
    addBlocked() {
      return this.$store.vault.busy || this.chosen() === "";
    },

    async begin() {
      this.picking = true;
      this.text = "";
      this.error = "";
      await this.list();
    },
    cancel() {
      this.picking = false;
      clearTimeout(this.timer);
    },
    typed() {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.list(), TYPING_MS);
    },
    async pick(row: OutsideRow) {
      const { dir } = this.listed;
      const sep = this.sep();
      if (row.kind === "up") this.text = parentText(trimmed(dir));
      else this.text = withSep(dir, sep) + row.name + (row.kind === "folder" ? sep : "");
      if (row.kind !== "file") await this.list();
    },
    // `dir.list` with files; for a project on a peer, on that peer's computer.
    listPayload(): CommandPayload {
      const daemon = WBFleet.refDaemon(this.$store.vault.repo);
      if (daemon === "") return { files: true };
      return this.$store.vault.payload({ files: true, daemon });
    },
    async list() {
      const seq = ++this.seq;
      const payload = this.listPayload();
      if (this.text !== "") payload["path"] = this.text;
      const reply = await window.WBDaemon.observe("dir.list", payload).catch(() => null);
      if (seq !== this.seq) return;
      if (reply === null || WBFail.isError(reply)) {
        this.listed = nothing();
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        return;
      }
      this.error = "";
      this.active = -1;
      this.listed = listedOf(reply);
      if (this.text === "") this.text = withSep(this.listed.dir, sepIn(this.listed.dir));
    },
    async add() {
      const path = this.chosen();
      if (path === "") return;
      this.picking = !(await this.$store.vault.request("vault.add", { path }));
    },
  });
}
