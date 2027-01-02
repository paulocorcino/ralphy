/* ---------------------------------------------------------------------------
   The pane of one image, volume or network of the Containers tab (ADR-0105 D9, D17;
   ADR-0073 D2).

   `wbContainersObjectDetail` is on the pane, beside `wbContainersObjects`, which holds
   the selection and tells it as an event. It reads the object when the selection
   changes, and again with each read of the containers, which follows a change.
   `wb-containers-object-pane.ts` writes what it shows.

   `main.ts` registers it as `wbContainersObjectDetail` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { programOf } from "./wb-containers-actions.ts";
import { queryOf } from "./wb-containers-facts.ts";
import { engineIn, RUNS } from "./wb-containers-hosts.ts";
import { COMPOSE_MAKES } from "./wb-containers-removal-view.ts";
import {
  iconOf,
  objectNotice,
  paneOf,
  readingText,
  unreadText,
} from "./wb-containers-object-pane.ts";
import type { ObjectPane, PaneFact } from "./wb-containers-object-pane.ts";
import { containerName } from "./wb-containers-objects-view.ts";
import type { ObjectSelection, ObjectShown } from "./wb-containers-objects.ts";
import { openFile, projectName } from "./wb-containers-origin.ts";
import { isImageReference } from "./wb-containers-pull.ts";
import { lastAsked, readsInTurn } from "./wb-containers-reads.ts";
import type { DaemonContainers, ObjectDetailReply } from "./wb-containers-wire.d.ts";
import { sendDocument, sendWindow } from "./wb-events.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

/** The removal of the one object `target`. `isComposed`: a compose project made it. */
function removalOf(target: ObjectSelection, size: number | null, isComposed: boolean) {
  const { kind, daemon, engine, id, name, where: place } = target;
  const at = { daemon, engine, id, place };
  switch (kind) {
    case "images":
      return { ...at, kind: "image" as const, name };
    case "volumes":
      return { ...at, kind, name: `volume ${name}`, sizes: size === null ? {} : { [id]: size } };
    case "networks":
      return { ...at, kind, name: `network ${name}`, lead: isComposed ? COMPOSE_MAKES : "" };
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}

const noPane = (): ObjectPane | null => null;

type Reading = {
  target: ObjectSelection | null;
  local: boolean;
  size: number | null;
  reply: ObjectDetailReply | null;
};
type Paned = { target: ObjectSelection | null; pane(): ObjectPane | null };
type Removing = { removeOff(): boolean };

export function wbContainersObjectDetail() {
  // Counts the selections: a reply about another object is not shown.
  let selections = 0;
  // Each selection has its own: a new object does not wait for a slow read of another one.
  let reads = readsInTurn<number>(lastAsked);
  return component([], {
    target: null as ObjectSelection | null,
    /** The object is on the daemon of the page. */
    local: false,
    /** The measured size of a volume. */
    size: null as number | null,
    /** The daemon of the page, which is the first row of the list of the containers. */
    own: "",
    /** The last list, which says whether an engine has its program. */
    daemons: [] as DaemonContainers[],
    reply: null as ObjectDetailReply | null,
    notice: "",
    noticeText: "",
    more: drawMoreDetail,

    select({ selected, size }: ObjectShown) {
      this.size = size;
      // The list says the selection again when a size was measured.
      if (selected === this.target) return;
      selections += 1;
      reads = readsInTurn<number>(lastAsked);
      this.target = selected;
      this.local = selected !== null && (selected.daemon ?? "") === this.own;
      this.reply = null;
      this.noticeText = "";
      this.notice = selected === null ? "" : readingText(selected.kind);
      if (selected !== null) void this.read(selected);
    },
    listed({ daemons }: { daemons: DaemonContainers[] }) {
      this.own = daemons[0]?.daemon ?? "";
      this.daemons = daemons;
      if (this.target !== null) void this.read(this.target);
    },
    read(target: ObjectSelection) {
      return reads.ask(selections, (turn) => this.readNow(target, turn));
    },
    async readNow(target: ObjectSelection, turn: number) {
      if (turn !== selections) return;
      try {
        const query = { kind: target.kind, ...queryOf(target) };
        const res = await apiFetch("GET /api/containers/detail?kind", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await res.json();
        if (turn !== selections) return;
        this.reply = reply;
        this.notice = objectNotice(reply, target.kind);
        this.noticeText = "failure" in reply ? (reply.failure.engine_text ?? "") : "";
      } catch {
        if (turn !== selections) return;
        this.notice = unreadText(target.kind);
        this.noticeText = "";
      }
    },
    back() {
      sendWindow(window, "workbench:containers-object-deselect");
    },
    pane(this: AlpineMagics & Reading) {
      if (this.target === null) return noPane();
      return paneOf(this.reply, this.size, (repo) => projectName(this, repo));
    },
    icon() {
      return this.target === null ? "" : iconOf(this.target.kind);
    },
    name(this: AlpineMagics & Paned) {
      return this.pane()?.name ?? this.target?.name ?? "";
    },
    badges(this: AlpineMagics & Paned) {
      return this.pane()?.badges ?? [];
    },
    place(this: AlpineMagics & Paned) {
      const rest = this.pane()?.place ?? [];
      return [this.target?.where ?? "", ...rest].filter(Boolean).join(" · ");
    },
    used(this: AlpineMagics & Paned) {
      return this.pane()?.used ?? "";
    },
    dockerfile(this: AlpineMagics & Paned) {
      return this.pane()?.dockerfile?.path ?? "";
    },
    inProject(this: AlpineMagics & Paned & Reading) {
      const repo = this.pane()?.dockerfile?.repo;
      return repo === undefined ? "" : `In project ${projectName(this, repo)}`;
    },
    openDockerfile(this: AlpineMagics & Paned & Reading) {
      openFile(this, this.pane()?.dockerfile ?? undefined);
    },
    facts(this: AlpineMagics & Paned) {
      return this.pane()?.facts ?? [];
    },
    openFact(this: AlpineMagics & Reading, { file }: PaneFact) {
      openFile(this, file ?? undefined);
    },
    layers(this: AlpineMagics & Paned) {
      return this.pane()?.layers ?? [];
    },
    tables(this: AlpineMagics & Paned) {
      return this.pane()?.tables ?? [];
    },
    actionsShown(this: AlpineMagics & Paned) {
      return this.pane() !== null;
    },
    /** The first tag of the image, which "Pull again" pulls, or "". */
    pullable() {
      const tag = this.reply?.state === "ready" ? this.reply.image?.tags[0] : undefined;
      return tag !== undefined && isImageReference(tag) ? tag : "";
    },
    pullMissing() {
      return programOf(this.daemons, this.target?.daemon, this.target?.engine) ?? "";
    },
    pullTitle() {
      return this.pullMissing() || "Pull again";
    },
    pullOff() {
      return this.pullMissing() !== "";
    },
    pullAgain() {
      const reference = this.pullable();
      if (this.target === null || reference === "" || this.pullOff()) return;
      const { daemon, engine } = this.target;
      sendDocument(document, "workbench:containers-pull", { daemon, engine, reference });
    },
    /** The containers that use the object, by name, or "". */
    users() {
      if (this.reply?.state !== "ready") return "";
      const { image, volume, network } = this.reply;
      const users = (image ?? volume ?? network)?.containers ?? [];
      return [...new Set(users.map((one) => containerName(one)))].join(", ");
    },
    inUse() {
      return this.users() !== "";
    },
    removing() {
      return engineIn(this.daemons, this.target)?.removing !== undefined;
    },
    removeShown() {
      return this.target?.builtIn === false;
    },
    /** Whether the daemon of the object has no verb that removes it. */
    isTooOld() {
      const { target } = this;
      if (target === null || target.kind === "images") return false;
      return engineIn(this.daemons, target)?.removes?.includes(target.kind) !== true;
    },
    hasEngine() {
      return engineIn(this.daemons, this.target) !== undefined;
    },
    removeOff() {
      return this.inUse() || this.removing() || !this.hasEngine() || this.isTooOld();
    },
    removeTitle() {
      if (this.inUse()) return `Used by ${this.users()}`;
      if (!this.hasEngine()) return "This engine is no longer here.";
      if (this.isTooOld()) return "Update Ralphy on this computer to remove this.";
      return this.removing() ? RUNS : "Remove…";
    },
    remove(this: AlpineMagics & Paned & Reading & Removing, button: HTMLElement) {
      const { target, reply, size } = this;
      if (target === null || this.removeOff()) return;
      const name = this.pane()?.name ?? target.name;
      const network = reply?.state === "ready" ? reply.network : undefined;
      button.focus();
      const asked = removalOf({ ...target, name }, size, network?.compose != null);
      sendWindow(window, "workbench:containers-remove", { target: asked });
    },
    leftOut(this: AlpineMagics & Paned) {
      return this.pane()?.truncated === true;
    },
  });
}
