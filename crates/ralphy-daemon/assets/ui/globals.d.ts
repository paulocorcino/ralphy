// The names a module reads on `window` or bare (ADR-0075 D9): the page instances
// and the event bus, each with only what a module calls. Vendored types:
// `globals-vendor.d.ts`. The gestures of `WB.emit`: `globals-actions.d.ts`. The files
// that a pane opens: `globals-files.d.ts`.

/** A value JSON can carry. */
type JsonValue =
  | string
  | number
  | boolean
  | null
  | JsonValue[]
  | { [key: string]: JsonValue | undefined };

/** The `payload` of a command: the verb's arguments. */
type CommandPayload = {
  repo?: string | null | undefined;
  checkout?: string;
  [field: string]: JsonValue | undefined;
};

// The lib's type for `filter(Boolean)` keeps the falsy members.
// oxlint-disable-next-line eslint/no-redeclare -- merges into the lib's `Array`
interface Array<T> {
  filter(predicate: BooleanConstructor): Exclude<T, false | 0 | "" | null | undefined>[];
}

/** A command reply: `status` is "ok" or the reason it is not. A refusal
 * says why in `message` or `reason`. */
type DaemonReply = { status: string; message?: string; reason?: string };

/** A `tree.list` entry: a child of the listed directory. */
type TreeEntry = { name: string; dir: boolean; ignored?: boolean };

/** A `file.read` reply: the text, the encoding it was decoded with, and
 * whether the file starts with a byte order mark; or why the daemon read
 * nothing. The daemon sends no other `status` for this verb. */
type FileReadReply = FileReadOk | (DaemonReply & { status: "error" });

/** A `file.read` reply with the file's text. */
type FileReadOk = { status: "ok"; content: string; encoding: string; bom: boolean };

/** A file Write verb's reply: a refused encoding names the first character it
 * could not take. */
type WriteReply = DaemonReply & { char_index?: number };

/** The reply each verb adds to `DaemonReply` (the shapes in `ui-tests/fixtures`
 * and the daemon's reply structs). A Query verb nests the CLI's JSON under one
 * field. A verb not listed here answers only `DaemonReply`. */
interface DaemonReplies {
  "tree.list": DaemonReply & { entries?: TreeEntry[] };
  "tree.find": DaemonReply & { hits?: { path: string; dir: boolean }[]; truncated?: boolean };
  "tree.grep": DaemonReply & { hits?: { path: string; count: number }[]; truncated?: boolean };
  "file.read": FileReadReply;
  /** One path: `size` and `type` come for a file only, `modified` in Unix
   * milliseconds. `type.image` is the extension the image type is written with. */
  "file.stat": DaemonReply & {
    name?: string;
    kind?: "file" | "folder";
    size?: number;
    modified?: number;
    readonly?: boolean;
    ignored?: boolean;
    type?: {
      class: "text" | "image" | "binary" | "too_large";
      encoding?: string;
      bom?: boolean;
      image?: string;
    };
  };
  /** One folder. With `truncated` the numbers are a lower bound. A second walk
   * while one runs answers `reason: "busy"`. */
  "tree.size": DaemonReply & {
    bytes?: number;
    files?: number;
    dirs?: number;
    ignored_bytes?: number;
    truncated?: boolean;
  };
  "file.image": DaemonReply & { mediaType?: string; base64?: string };
  /** The entries of an archive. `compressedSize` comes for a zip only, `modified`
   * in Unix milliseconds. With `truncated` the list is partial. */
  "file.entries": DaemonReply & {
    entries?: {
      path: string;
      size: number;
      compressedSize?: number;
      folder: boolean;
      modified: number | null;
    }[];
    truncated?: boolean;
  };
  /** The token of the route that serves an HTML file with its scripts. */
  "file.preview": DaemonReply & { token?: string };
  "file.write": WriteReply;
  "file.create": WriteReply;
  "file.rename": WriteReply;
  "file.copy": WriteReply;
  /** `modified`: when the note was last saved, in Unix milliseconds. */
  "note.read": DaemonReply & { markdown?: string; modified?: number | null };
  "note.write": WriteReply;
  /** The path the daemon saved the pasted image at. */
  "image.write": DaemonReply & { path?: string };
  /** One part of an upload: `received` while the file is not complete, `path`
   * and `result` on the last part, `expected` with `reason: "offset"`. */
  "file.upload": DaemonReply & {
    received?: number;
    expected?: number;
    path?: string;
    result?: string;
  };
  "runs.list": DaemonReply & {
    runs?: import("./wb-runs.ts").RunSnapshot[];
    unreadable?: { runid: string; reason: string }[];
  };
  "branch.list": DaemonReply & { branches?: import("./wb-branch-order.ts").BranchListing };
  "worktree.list": DaemonReply & { checkouts?: import("./wb-project.ts").Listing };
  "changes.list": DaemonReply & { changes?: { changes?: import("./wb-changes.ts").ChangeRow[] } };
  "sync.status": DaemonReply & { sync?: { sync?: import("./wb-changes.ts").SyncBody } };
  /** `blob.status`: `present`, `absent` or `refused`. */
  "blob.read": DaemonReply & {
    blob?: { status?: string; content?: string | null; reason?: string | null };
  };
  "board.list": DaemonReply & {
    board?: {
      issues?: import("./wb-kanban.ts").BoardRow[];
      labels?: import("./wb-kanban.ts").BoardLabel[];
    };
  };
  "issue.show": DaemonReply & { issue?: import("./wb-kanban.ts").IssueDetail };
  /** The repo's resolved settings. */
  "config.get": DaemonReply & { config?: { [key: string]: JsonValue | undefined } };
  "host.aliases": DaemonReply & { aliases?: import("./wb-hosts.ts").Alias[] };
  "host.key": DaemonReply & { key?: import("./wb-hosts.ts").KeyReply };
  /** `needs` is set when git on that computer has no name and email. */
  "project.add": DaemonReply & {
    slug?: string;
    name?: string;
    path?: string;
    needs?: "gitIdentity";
  };
  /** `enabled` is the setting the daemon now keeps. */
  "quota.enable": DaemonReply & { enabled?: boolean };
  "containers.enable": DaemonReply & { enabled?: boolean };
  /** The operations on a container: `ok` also when it already was so. */
  "engine.container.start": import("./wb-containers-wire.d.ts").OperationReply;
  "engine.container.stop": import("./wb-containers-wire.d.ts").OperationReply;
  "engine.container.restart": import("./wb-containers-wire.d.ts").OperationReply;
  "engine.volume.size": import("./wb-containers-wire.d.ts").VolumeSizesReply;
  /** What the operator confirmed, and what became of each item. */
  "engine.container.remove": import("./wb-containers-removal-wire.d.ts").RemovalReply;
  "engine.containers.remove": import("./wb-containers-removal-wire.d.ts").RemovalStarted;
  "engine.removal.cancel": DaemonReply;
  "engine.removal.close": DaemonReply;
  "engine.compose.remove": import("./wb-containers-removal-wire.d.ts").RemovalReply;
  "engine.image.remove": import("./wb-containers-removal-wire.d.ts").RemovalReply;
  /** The values that the detail of a container marks; refused on a plain connection. */
  "engine.container.reveal": import("./wb-containers-wire.d.ts").RevealReply;
  /** The setting the daemon now keeps. */
  "consoles.automatic-sleep": DaemonReply & { on?: boolean; minutes?: number };
  "consoles.automatic-sleep.status": DaemonReply & { on?: boolean; minutes?: number };
  "consoles.automatic-start": DaemonReply & { on?: boolean };
  "consoles.automatic-start.status": DaemonReply & { on?: boolean };
  "dir.list": DaemonReply & {
    entries?: { name: string; repo: boolean; added: boolean; error?: string }[];
    /** How many folders the list left out. */
    more?: number;
    /** The files of the folder, when the request asks for them. */
    files?: string[];
    /** How many files the list left out, sent with `files`. */
    more_files?: number;
    /** The folder a first list starts at. */
    start?: string;
    dir?: { path: string; root: string | null; added: boolean };
  };
}

/** The reply to `verb`. */
type ReplyOf<V extends string> = V extends keyof DaemonReplies ? DaemonReplies[V] : DaemonReply;

/** One update of a streamed verb (`WBDaemon.spawn`). */
type SpawnStatus =
  | { status: "spawned"; pid: number }
  | { status: "output"; chunk: string }
  | { status: "exited"; code: number | null }
  | { status: "error"; message?: string };

/** A `[0x02][JSON]` frame the daemon pushes on a subscription socket. */
type PushFrame = { verb: string; payload?: PushPayload };

/** What a push names: the repo, and the dir or the reason for a tree push, or
 * the `tab` that wrote the desk. */
type PushPayload = {
  repo?: string;
  path?: string;
  checkout?: string | null;
  reason?: string;
  tab?: string;
};

/** The `/ws` heartbeat: who the daemon is and how long it has been up. */
type Presence = { name: string | null; avatar: string | null; uptime_secs: number; build?: string };

interface Window {
  /** As the global `clearInterval` below: a `null` id clears nothing. */
  clearInterval(id: number | null | undefined): void;
  /** The daemon door (`wb-daemon.ts`). */
  WBDaemon: import("./wb-daemon.ts").WBDaemonApi;
  Alpine: {
    data(name: string, factory: () => object): void;
    directive(
      name: string,
      handler: (
        el: HTMLElement,
        directive: AlpineDirective,
        utilities: AlpineDirectiveUtilities,
      ) => void,
    ): void;
    store(name: "projects"): import("./wb-projects-store.ts").ProjectsStore;
    store(name: "runs"): import("./wb-runs-store.ts").RunsStore;
    store(name: "board"): import("./wb-board-store.ts").BoardStore;
    store(name: "checkouts"): import("./wb-checkouts-store.ts").CheckoutsStore;
    store(name: "connection"): import("./wb-connection-store.ts").ConnectionStore;
    store(name: "release"): import("./wb-release-store.ts").ReleaseStore;
    store(name: "modals"): import("./wb-modals-store.ts").ModalsStore;
    store(name: "tabs"): import("./wb-tabs-store.ts").TabsStore;
    store(name: "uploads"): import("./wb-uploads-store.ts").UploadsStore;
    store(name: "vault"): import("./wb-vault-store.ts").VaultStore;
    store(name: string, value: object): void;
    raw<T>(value: T): T;
    nextTick(callback: () => void): Promise<void>;
    start(): void;
  };
  /** The event bus of `app.ts`, or the opener bridge of a torn-off page. */
  WB: {
    emit<K extends WorkbenchActionName>(action: K, ...detail: WorkbenchEmitArgs<K>): void;
  };
  /** The consoles (`wb-console.ts`). */
  WBConsole: ReturnType<typeof import("./wb-console.ts").createConsole>;
  /** `app.ts`: `shell()`, and the live instance of it Alpine built. */
  shell: () => object;
  getShell(): import("./app.ts").Shell | null;
  WBRuns: { output(text: string): void };
  /** The note cards (`wb-notes.ts`). */
  WBNotes: ReturnType<typeof import("./wb-notes.ts").createNotes>;
  /** The file pane (`wb-file-viewer.ts`). */
  WBViewer: ReturnType<typeof import("./wb-file-viewer.ts").createViewer>;
  /** The vendored lucide (`vendor/lucide.js`). */
  lucide: {
    icons: Record<string, LucideIcon | undefined>;
    createElement(node: LucideNode): SVGElement;
  };
}

// The `workbench:*` events (#633): every name a module or a page sends or hears,
// with its `detail` (`null` for none). `src/tests/` fails on a name not listed here.

/** The `workbench:*` events sent on `window`. The `-open` events that
 * `index.html` sends with `$dispatch` reach the window, where a dialog hears
 * them with `.window`. */
interface WindowEventMap {
  /** The open project changed: the project now open and the one that was. */
  "workbench:project-changed": CustomEvent<{ slug: string | null; previous: string | null }>;
  /** The Alpine store `runs` kept a read of the open project's runs. */
  "workbench:runs-read": CustomEvent<null>;
  /** The runs socket of the open project says its run snapshots changed. */
  "workbench:runs-dirty": CustomEvent<null>;
  /** The Runs panel closed. */
  "workbench:runs-closed": CustomEvent<null>;
  /** Open the Runs panel on the run that works on this issue. */
  "workbench:run-open": CustomEvent<{ issue: number }>;
  /** Show a run in the Runs panel (wb-runs-panel.ts). */
  "workbench:run-select": CustomEvent<{ repo: string; runid: string }>;
  /** A chunk of the raw output of a run the daemon started. */
  "workbench:run-output": CustomEvent<{ text: string }>;
  /** A verb the daemon ran failed or ended; `message` says how. */
  "workbench:run-verb-failed": CustomEvent<{ message: string }>;
  /** A refresh trigger of the board (#301); the board's predicate decides. */
  "workbench:board-refresh": CustomEvent<{ trigger: string }>;
  /** The board opened. */
  "workbench:board-opened": CustomEvent<null>;
  /** Open the board's detail of this issue. */
  "workbench:issue-open": CustomEvent<{ issue: number }>;
  /** Read the change set and the branch of the project `ref`. */
  "workbench:changes-read": CustomEvent<{ ref: string }>;
  /** `ref` has a new checkout: its change-set and branch reads start over. */
  "workbench:changes-forget": CustomEvent<{ ref: string }>;
  /** The Changes view opened: read it again if it is on screen. */
  "workbench:changes-refresh": CustomEvent<null>;
  /** The open checkout's HEAD moved. */
  "workbench:head-moved": CustomEvent<{ ref: string }>;
  "workbench:menus-close": CustomEvent<null>;
  "workbench:fleet-read": CustomEvent<null>;
  /** A sleeping peer woke. */
  "workbench:peer-woken": CustomEvent<{ daemon: string }>;
  "workbench:checkout-changed": CustomEvent<null>;
  /** Open the branch dialog for this project (wb-branch-dialog.ts). */
  "workbench:branch-open": CustomEvent<{ project: import("./wb-project.ts").Project }>;
  /** Open the checkout menu of this project under `anchor` (wb-branch-dialog.ts). */
  "workbench:checkout-menu": CustomEvent<{
    project: import("./wb-project.ts").Project;
    anchor: HTMLElement;
  }>;
  "workbench:panels-reread": CustomEvent<null>;
  /** The daemon said whether this browser may read (`authed`), whether the
   * login asks for a password, its policy, and whether the page came over
   * plain http on the network (the Alpine store `connection`). */
  "workbench:auth-read": CustomEvent<{
    authed: boolean;
    password: boolean;
    policy: "localhost" | "bearer" | "session";
    plainHttp: boolean;
  }>;
  /** Read the project list again; `git` reads the change set and the branch too. */
  "workbench:repos-reread": CustomEvent<{ git: boolean }>;
  /** Read the live sessions again. */
  "workbench:sessions-reread": CustomEvent<null>;
  /** Read the saved desk again. */
  "workbench:desk-reread": CustomEvent<null>;
  /** Read the release view again. */
  "workbench:release-reread": CustomEvent<null>;
  /** Read the attention list again (wb-attention.ts). */
  "workbench:attention-reread": CustomEvent<null>;
  /** Read the login notices again (wb-login-notice.ts). */
  "workbench:logins-reread": CustomEvent<null>;
  /** Add a canvas tab once and bring it to the front. */
  "workbench:tab-open": CustomEvent<{ tab: import("./wb-shell-types.d.ts").CanvasTab }>;
  /** Open the load summary of a machine. */
  "workbench:machine-open": CustomEvent<{ daemon: string | null }>;
  /** Open the Spend tab. */
  "workbench:spend-open": CustomEvent<null>;
  /** Read the Spend tab again: the open project changed. */
  "workbench:spend-refresh": CustomEvent<null>;
  /** The Spend tab came to the front. */
  "workbench:spend-shown": CustomEvent<null>;
  "workbench:log-off": CustomEvent<null>;
  /** The daemon accepted a login (wb-login.ts): read the gated desk and tabs again. */
  "workbench:logged-in": CustomEvent<null>;
  /** Re-list the directory `rel`, then show `reveal`. */
  "workbench:tree-dirty": CustomEvent<{ rel: string; reveal?: string }>;
  "workbench:file-search-open": CustomEvent<null>;
  /** Ask where to move the row at the full rel path `from`. */
  "workbench:move-open": CustomEvent<{ from: string }>;
  /** Open the `⋯` menu of this project under `anchor` (wb-worktrees-dialog.ts). */
  "workbench:project-menu": CustomEvent<{
    project: import("./wb-project.ts").Project;
    anchor: HTMLElement;
  }>;
  "workbench:upload-open": CustomEvent<import("./wb-files-upload.ts").UploadOpen>;
  "workbench:move-confirmed": CustomEvent<{ from: string; to: string }>;
  /** Show the properties of the row at the rel path `path` ("" is the project root). */
  "workbench:properties-open": CustomEvent<{ path: string; isFolder: boolean }>;
  "workbench:whats-new-open": CustomEvent<null>;
  "workbench:security-open": CustomEvent<null>;
  /** Show the first-run setup page, or ask for the setup code. */
  "workbench:setup-open": CustomEvent<null>;
  /** Read the setup status again (a `setup.dirty` push, or a dismiss). */
  "workbench:setup-reread": CustomEvent<null>;
  /** Read the update job of the hosts again (an `updates.dirty` push). */
  "workbench:updates-reread": CustomEvent<null>;
  "workbench:about-open": CustomEvent<null>;
  "workbench:settings-open": CustomEvent<null>;
  /** Select the section that the Settings dialog shows. */
  "workbench:settings-section": CustomEvent<{ section: string }>;
  /** The daemon said whether its containers view is on (wb-containers.ts). */
  "workbench:containers-state": CustomEvent<{ on: boolean }>;
  /** The list of the Containers tab selected a container, or none. */
  "workbench:containers-select": CustomEvent<{
    selected: import("./wb-containers.ts").Selection | null;
    holding: boolean;
  }>;
  /** The detail pane closes itself: the list drops its selection. */
  "workbench:containers-deselect": CustomEvent<null>;
  /** The list of the Containers tab was read. */
  "workbench:containers-listed": CustomEvent<{
    daemons: import("./wb-containers-wire.d.ts").DaemonContainers[];
    /** The user asked for this read with Refresh. */
    fresh: boolean;
  }>;
  /** Which list of the Containers tab shows, and what its header filters. */
  "workbench:containers-list": CustomEvent<import("./wb-containers-objects.ts").ListShown>;
  /** The object of those lists that the pane shows, or none. */
  "workbench:containers-object": CustomEvent<import("./wb-containers-objects.ts").ObjectShown>;
  /** That pane closes itself. */
  "workbench:containers-object-deselect": CustomEvent<null>;
  /** The numbers of the list that shows, for the header. */
  "workbench:containers-tally": CustomEvent<import("./wb-containers-objects-view.ts").Tally>;
  /** A list of images, volumes or networks was read. */
  "workbench:containers-list-read": CustomEvent<{
    list: import("./wb-containers-wire.d.ts").ObjectKind;
    daemons: import("./wb-containers-wire.d.ts").DaemonContainers[];
  }>;
  /** The detail pane ended an operation on a container. */
  "workbench:containers-operated": CustomEvent<null>;
  /** Open the removal dialog. */
  "workbench:containers-remove": CustomEvent<{
    target: import("./wb-containers-removal-view.ts").RemovalTarget;
  }>;
  /** The daemon began a removal that this page asked for. */
  "workbench:containers-removal-begun": CustomEvent<import("./wb-containers-removing.ts").Begun>;
  /** Show in the removal dialog what a removal left. */
  "workbench:containers-removal-show": CustomEvent<
    import("./wb-containers-removing-view.ts").LeftLine
  >;
  /** Open the dialog that pulls an image. */
  "workbench:containers-pull-open": CustomEvent<null>;
  /** Whether the Containers tab keeps its channel. */
  "workbench:containers-holding": CustomEvent<{ on: boolean }>;
  /** The container whose log to follow, or none, and whether it runs. */
  "workbench:containers-tail": CustomEvent<import("./wb-containers-logs.ts").Tail>;
  /** The container that the detail pane shows, on which tab. */
  /** The samples of load of each container changed (wb-containers.ts). */
  "workbench:containers-load": CustomEvent<{ ring: import("./wb-containers-load.ts").Ring }>;
  "workbench:containers-view": CustomEvent<import("./wb-containers-origin.ts").PaneView>;
  /** The followed log ended because its container did. */
  "workbench:containers-log-ended": CustomEvent<null>;
  "workbench:help-open": CustomEvent<null>;
  "workbench:add-project-open": CustomEvent<null>;
  "workbench:hosts-open": CustomEvent<null>;
  "workbench:vault-open": CustomEvent<null>;
  /** The vault password reminder was clicked: show the check of this vault. */
  "workbench:vault-check": CustomEvent<{ repo: string; checkout: string }>;
  /** The vault of the modal opened with its password. */
  "workbench:vault-unlocked": CustomEvent<null>;
  "workbench:vault-close": CustomEvent<null>;
  "workbench:vault-add-file": CustomEvent<null>;
  "workbench:vault-new-secret": CustomEvent<null>;
  /** Close the vault modal (the Command panel opened a console). */
  "workbench:vault-dismiss": CustomEvent<null>;
  /** Open the profile menu of a secret under its chips (wb-vault-profiles.ts). */
  "workbench:vault-profiles-open": CustomEvent<import("./wb-vault-profiles.ts").ProfilesOpen>;
  /** Save the profiles of a secret (the secrets section sends the save). */
  "workbench:vault-profiles-save": CustomEvent<import("./wb-vault-profiles.ts").ProfilesSave>;
  /** Show the Restore list; `repo` fixes the target project, null lets the operator choose. */
  "workbench:cloud-restore-open": CustomEvent<{ repo: string | null }>;
}

/** The `workbench:*` events sent on `document`. */
interface DocumentEventMap {
  /** A gesture, for the daemon door and the shell. */
  "workbench:action": CustomEvent<WorkbenchAction>;
  /** Pull an image in a console (wb-console-ephemeral.ts). */
  "workbench:containers-pull": CustomEvent<import("./wb-console-ephemeral.ts").PullTarget>;
  "workbench:open-request": CustomEvent<OpenRequest>;
  "workbench:detach-request": CustomEvent<FileDescriptor>;
  "workbench:reattach-request": CustomEvent<FileDescriptor>;
  /** The divider between the two panes moved. */
  "workbench:split-ratio": CustomEvent<{ ratio: number }>;
  "workbench:canvas-resize": CustomEvent<{ width: number }>;
  /** How many consoles are open. */
  "workbench:consoles-changed": CustomEvent<{ count: number }>;
  /** Unfold the Consoles view of the sidebar. */
  "workbench:consoles-unfold": CustomEvent<null>;
  /** A console's title bar asks for its row menu at a point. */
  "workbench:console-menu": CustomEvent<{ id: string; clientX: number; clientY: number }>;
  "workbench:tab-shown": CustomEvent<{ id: string }>;
  "workbench:stage-extent": CustomEvent<import("./wb-types.d.ts").Size>;
  "workbench:columns-stale": CustomEvent<null>;
  /** A console's title bar asks to restore its column. */
  "workbench:column-restore": CustomEvent<{ id: string }>;
  /** A console's title bar asks for the columns list, under `rect`. */
  "workbench:column-open": CustomEvent<{ id: string; rect: DOMRect }>;
  /** A fence asks to open its consoles as columns. */
  "workbench:fence-columns": CustomEvent<{
    items: { id: string; rect: import("./wb-types.d.ts").Rect }[];
  }>;
  /** These consoles leave the columns. */
  "workbench:columns-leave": CustomEvent<{ ids: string[] }>;
  /** The shadow of a console in its own tab asks for that tab. */
  "workbench:console-tab-show": CustomEvent<{ id: string }>;
  "workbench:desk-restored": CustomEvent<null>;
  /** A card chose the file name of a never-saved note, before its first write. */
  "workbench:note-claimed": CustomEvent<{ id: string; claim: string }>;
  /** A card gave a never-saved note its file. */
  "workbench:note-named": CustomEvent<{ id: string; path: string }>;
}

// The page instances that modules name bare.
// oxlint-disable-next-line eslint/no-var -- a global `var` is a window property; `let` is not
declare var WBConsole: Window["WBConsole"],
  WBDaemon: Window["WBDaemon"],
  WBViewer: Window["WBViewer"],
  WB: Window["WB"];

// Clearing a `null` timer does nothing: the HTML timer API turns `null` into 0.
declare function clearTimeout(id: number | null | undefined): void;
declare function clearInterval(id: number | null | undefined): void;
