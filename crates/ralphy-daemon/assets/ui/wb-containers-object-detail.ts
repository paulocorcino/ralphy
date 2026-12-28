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
import { queryOf } from "./wb-containers-facts.ts";
import {
  iconOf,
  objectNotice,
  paneOf,
  readingText,
  unreadText,
} from "./wb-containers-object-pane.ts";
import type { ObjectPane, PaneFact } from "./wb-containers-object-pane.ts";
import type { ObjectSelection, ObjectShown } from "./wb-containers-objects.ts";
import { openFile, projectName } from "./wb-containers-origin.ts";
import type { DaemonContainers, ObjectDetailReply } from "./wb-containers-wire.d.ts";
import { sendWindow } from "./wb-events.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

const noPane = (): ObjectPane | null => null;

type Reading = {
  target: ObjectSelection | null;
  local: boolean;
  size: number | null;
  reply: ObjectDetailReply | null;
};
type Paned = { target: ObjectSelection | null; pane(): ObjectPane | null };

export function wbContainersObjectDetail() {
  // Only the last read that was asked is shown.
  let asked = 0;
  return component([], {
    target: null as ObjectSelection | null,
    /** The object is on the daemon of the page. */
    local: false,
    /** The measured size of a volume. */
    size: null as number | null,
    /** The daemon of the page, which is the first row of the list of the containers. */
    own: "",
    reply: null as ObjectDetailReply | null,
    notice: "",
    noticeText: "",
    more: drawMoreDetail,

    select({ selected, size }: ObjectShown) {
      this.size = size;
      // The list says the selection again when a size was measured.
      if (selected === this.target) return;
      asked += 1;
      this.target = selected;
      this.local = selected !== null && (selected.daemon ?? "") === this.own;
      this.reply = null;
      this.noticeText = "";
      this.notice = selected === null ? "" : readingText(selected.kind);
      if (selected !== null) void this.read(selected);
    },
    listed({ daemons }: { daemons: DaemonContainers[] }) {
      this.own = daemons[0]?.daemon ?? "";
      if (this.target !== null) void this.read(this.target);
    },
    async read(target: ObjectSelection) {
      asked += 1;
      const turn = asked;
      try {
        const query = { kind: target.kind, ...queryOf(target) };
        const res = await apiFetch("GET /api/containers/detail?kind", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await res.json();
        if (turn !== asked) return;
        this.reply = reply;
        this.notice = objectNotice(reply, target.kind);
        this.noticeText = "failure" in reply ? (reply.failure.engine_text ?? "") : "";
      } catch {
        if (turn !== asked) return;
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
    leftOut(this: AlpineMagics & Paned) {
      return this.pane()?.truncated === true;
    },
  });
}
