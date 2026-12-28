/* ---------------------------------------------------------------------------
   The Origin and Network tabs of the detail pane: the compose project and the
   files of a container, the layers of its image, the command and the Dockerfile
   rebuilt from the engine, the files that changed, its ports and its networks
   (ADR-0105 D17 to D19).

   `wbContainersOrigin` is nested in the pane of `wb-containers-detail.ts`,
   which says which container shows on which tab. Both tabs show one read of
   `GET /api/containers/origin`; the ports are those of the detail
   (`wb-containers-network.ts`).

   `main.ts` registers it as `wbContainersOrigin` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import type { DetailView } from "./wb-containers-detail.ts";
import { keyOf, sizeText, noticeOf, queryOf, READING, UNREAD } from "./wb-containers-facts.ts";
import { networkRows, publishedPorts, reachesOf, withRunning } from "./wb-containers-network.ts";
import type { PublishedPort } from "./wb-containers-network.ts";
import type {
  ContainerDetail,
  DaemonContainers,
  FileChange,
  OriginFacts,
  OriginReply,
  ProjectFile,
} from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { classify } from "./wb-file-paths.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";
import { copyText } from "./wb-port-action.ts";

/** What the pane says: the container it shows while the Containers tab is in front. */
export type PaneView = {
  target: Selection | null;
  view: DetailView;
  detail: ContainerDetail | null;
  /** The container is on the daemon of the page. */
  local: boolean;
};

type Reader = {
  /** The tab that shows, while the Containers tab is in front with a container. */
  view: DetailView | "";
  target: Selection | null;
  local: boolean;
  detail: ContainerDetail | null;
  origin: OriginFacts | null;
  notice: string;
  noticeText: string;
  /** The last list, which says which neighbors still run. */
  daemons: DaemonContainers[];
  /** Which text or port of this container was copied last. */
  copied: string;
  take(reply: OriginReply): void;
  read(target: Selection): Promise<void>;
};

const readsOrigin = (view: DetailView) => view === "origin" || view === "network";

// What tells that the shown container itself changed. A read of the origin asks the engine for
// the history and the changes of the disk, so a change of another container makes none.
const factsKey = (detail: ContainerDetail | null) =>
  detail === null ? "" : JSON.stringify([detail.state, detail.started, detail.networks]);

/** The read of the origin: it reads only while one of its two tabs shows a container. */
function originReader() {
  // Only the last read that was asked is shown.
  let asked = 0;
  let shown = "";
  // The last facts of the shown container. An engine that is away gives none.
  let facts = "";
  let reading = false;
  // Takes the facts of a new detail, and tells whether the origin must be read for them.
  const seesChange = (now: string, origin: OriginFacts | null) => {
    if (now === "") return false;
    const changed = facts !== "" && now !== facts;
    facts = now;
    return changed || (origin === null && !reading);
  };
  return {
    follow(reader: Reader, at: PaneView) {
      const target = readsOrigin(at.view) ? at.target : null;
      reader.view = target === null ? "" : at.view;
      reader.detail = at.detail;
      reader.local = at.local;
      const key = target === null ? "" : keyOf(target);
      const now = factsKey(at.detail);
      if (key === shown) {
        if (target !== null && seesChange(now, reader.origin)) void reader.read(target);
        return;
      }
      shown = key;
      facts = now;
      reading = false;
      asked += 1;
      reader.target = target;
      reader.origin = null;
      reader.copied = "";
      reader.noticeText = "";
      reader.notice = target === null ? "" : READING;
      if (target !== null) void reader.read(target);
    },
    async read(reader: Reader, target: Selection) {
      asked += 1;
      const turn = asked;
      reading = true;
      try {
        const query = queryOf(target);
        const res = await apiFetch("GET /api/containers/origin?id", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await res.json();
        if (turn === asked) reader.take(reply);
      } catch {
        if (turn !== asked) return;
        reader.notice = UNREAD;
        reader.noticeText = "";
      } finally {
        if (turn === asked) reading = false;
      }
    },
  };
}

const counted = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

const CHANGES: Record<FileChange["kind"], { kind: string; tone: string }> = {
  changed: { kind: "Changed", tone: "tone-warn" },
  added: { kind: "Added", tone: "tone-live" },
  deleted: { kind: "Deleted", tone: "tone-danger" },
};

const RUN_SHELLS = { powershell: "For PowerShell", posix: "For a POSIX shell" };

const fileText = ({ repo, path }: ProjectFile, name: string) =>
  `${name === "" ? repo : name} · ${path}`;

/** The rows of the Compose card; `nameOf` gives the name of a project. */
function composeRowsOf(origin: OriginFacts, nameOf: (repo: string) => string) {
  const { compose, dockerfile } = origin;
  const file = compose?.file;
  const rows = [
    { label: "Project", text: compose?.project ?? "" },
    { label: "File", text: file === undefined ? "" : fileText(file, nameOf(file.repo)) },
    { label: "Service", text: compose?.service ?? "" },
    { label: "Build", text: dockerfile?.path ?? "" },
  ];
  return rows.filter((row) => row.text !== "");
}

type Origin = Reader;
type Shell = Origin & AlpineMagics;

/** What opens a file of a project: the daemon that answered, and whether it is the page's. */
export type Opener = AlpineMagics & { target: { daemon: string | null } | null; local: boolean };

// The ref of a project of the daemon that answered: a peer's has its composite key.
function refOf({ target, local }: Opener, repo: string): string {
  const daemon = target?.daemon ?? "";
  return local || daemon === "" ? repo : `${daemon}/${repo}`;
}

export function projectName(shell: Opener, repo: string): string {
  const ref = refOf(shell, repo);
  const { projects } = shell.$store;
  return projects.projects.find((p) => projects.repoRef(p) === ref)?.name ?? repo;
}

export function openFile(shell: Opener, file: ProjectFile | undefined) {
  if (shell.target === null || file === undefined) return;
  const title = file.path.slice(file.path.lastIndexOf("/") + 1);
  const project = refOf(shell, file.repo);
  shell.$store.tabs.openTab({ project, path: file.path, title, ftype: classify(title) });
}

const noView = (): Reader["view"] => "";

export function wbContainersOrigin() {
  const reader = originReader();
  return component([], {
    view: noView(),
    target: null as Selection | null,
    local: false,
    detail: null as ContainerDetail | null,
    origin: null as OriginFacts | null,
    notice: "",
    noticeText: "",
    daemons: [] as DaemonContainers[],
    copied: "",
    more: drawMoreDetail,
    follow(this: Origin, at: PaneView) {
      reader.follow(this, at);
    },
    // A Refresh reads again; any other change comes with the detail, through `follow`.
    listed(this: Origin, { fresh, daemons }: { fresh: boolean; daemons: DaemonContainers[] }) {
      this.daemons = daemons;
      if (fresh && this.target !== null) void this.read(this.target);
    },
    async read(this: Origin, target: Selection) {
      await reader.read(this, target);
    },
    take(this: Origin, reply: OriginReply) {
      this.origin = reply.state === "ready" ? reply : null;
      this.notice = noticeOf(reply);
      this.noticeText = "failure" in reply ? (reply.failure.engine_text ?? "") : "";
    },
    onOrigin(this: Origin) {
      return this.view === "origin";
    },
    onNetwork(this: Origin) {
      return this.view === "network";
    },
    ready(this: Origin) {
      return this.origin !== null;
    },
    composeFile(this: Origin) {
      return this.origin?.compose?.file?.path ?? "";
    },
    dockerfile(this: Origin) {
      return this.origin?.dockerfile?.path ?? "";
    },
    composeShown(this: Origin) {
      return this.origin?.compose !== undefined || this.origin?.dockerfile !== undefined;
    },
    composeRows(this: Shell) {
      if (this.origin === null) return [];
      return composeRowsOf(this.origin, (repo) => projectName(this, repo));
    },
    inProject(this: Shell) {
      const repo = this.origin?.compose?.file?.repo ?? this.origin?.dockerfile?.repo;
      return repo === undefined ? "" : `In project ${projectName(this, repo)}`;
    },
    openCompose(this: Shell) {
      openFile(this, this.origin?.compose?.file);
    },
    openDockerfile(this: Shell) {
      openFile(this, this.origin?.dockerfile);
    },
    noSource(this: Origin) {
      const { origin } = this;
      return origin !== null && !origin.compose?.file && !origin.dockerfile;
    },
    rebuilt(this: Origin) {
      return (this.origin?.rebuilt?.lines ?? []).map((line, key) => ({ ...line, key }));
    },
    layers(this: Origin) {
      return (this.origin?.layers ?? []).map(({ text, size }, key) => ({
        key,
        text,
        size: sizeText(size),
      }));
    },
    imageName(this: Origin) {
      return this.detail?.image ?? "";
    },
    imageFacts(this: Origin) {
      const layers = this.origin?.layers ?? [];
      const size = layers.reduce((sum, layer) => sum + (layer.size ?? 0), 0);
      return `${sizeText(size)} · ${counted(layers.length, "layer")}`;
    },
    run(this: Origin) {
      return this.origin?.run ?? "";
    },
    /** Whose quotes the run command has. */
    runShell(this: Origin) {
      const shell = this.origin?.run_shell;
      return shell === undefined ? "" : RUN_SHELLS[shell];
    },
    changes(this: Origin) {
      return (this.origin?.changes ?? []).map(({ kind, path }) => ({ ...CHANGES[kind], path }));
    },
    changesCount(this: Origin) {
      const changes = this.origin?.changes;
      return changes ? counted(changes.length, "file") : "";
    },
    changesNote(this: Origin) {
      if (this.origin === null) return "";
      if (this.origin.changes === null) return "The engine did not answer in time.";
      return this.origin.changes.length === 0 ? "No file changed." : "";
    },
    leftOut(this: Origin) {
      return this.origin?.truncated === true;
    },
    copyLabel(this: Origin, what: string) {
      return this.copied === what ? "Copied" : "Copy";
    },
    copyIcon(this: Origin, what: string) {
      return this.copied === what ? "check" : "copy";
    },
    async copyRun(this: Origin) {
      this.copied = (await copyText(this.origin?.run ?? "")) ? "run" : "";
    },
    async copyRebuilt(this: Origin) {
      const lines = this.origin?.rebuilt?.lines ?? [];
      const text = lines.map((line) => line.text).join("\n");
      this.copied = (await copyText(text)) ? "rebuilt" : "";
    },
    ports(this: Origin) {
      if (this.target === null || this.detail === null) return [];
      return publishedPorts(this.detail, window.location.hostname, this.local);
    },
    noPorts(this: Origin & { ports(): PublishedPort[] }) {
      return this.detail !== null && this.ports().length === 0;
    },
    networks(this: Origin) {
      return networkRows(this.origin?.networks ?? []);
    },
    reaches(this: Origin) {
      return reachesOf(withRunning(this.origin?.networks ?? [], this.target, this.daemons));
    },
    addressLabel(this: Origin, port: PublishedPort) {
      return this.copied === port.key ? "Copied" : "Copy address";
    },
    async copyAddress(this: Origin, port: PublishedPort) {
      this.copied = (await copyText(port.copyText)) ? port.key : "";
    },
  });
}
