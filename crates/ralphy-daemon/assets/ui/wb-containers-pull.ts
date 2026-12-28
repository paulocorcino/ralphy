/* ---------------------------------------------------------------------------
   The pull of an image (ADR-0105 D15; ADR-0073 D2): its dialog.

   `wbContainersPull` hears `workbench:containers-pull-open`. It checks the name on the
   page by the rule of the daemon (`ralphy-containers/src/reference.rs`; both read the
   cases of `ui-tests/fixtures/containers/image-references.json`), so a mistyped name
   opens no console. The console runs the pull (`wb-console-ephemeral.ts`).

   `main.ts` registers it as `wbContainersPull` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { programOf } from "./wb-containers-actions.ts";
import { placed } from "./wb-containers-hosts.ts";
import { daemonNameOf, KINDS } from "./wb-containers-view.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import { sendDocument } from "./wb-events.ts";
import type { Group } from "./wb-fleet.ts";

const LONGEST = 255;
const PART = /^[a-z0-9]+(?:(?:\.|_|__|-+)[a-z0-9]+)*$/u;
const LABEL = /^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?$/u;
const TAG = /^\w[\w.-]{0,127}$/u;
const DIGEST = /^(?:sha256:[0-9a-f]{64}|sha512:[0-9a-f]{128})$/u;
/** 64 hex digits alone are an ID, and no engine pulls one. */
const ID = /^[0-9a-f]{64}$/u;
const PORT = /^\+?\d+$/u;

function isHost(host: string): boolean {
  const [name = "", port, ...more] = host.split(":");
  const number = Number(port);
  const fits = port === undefined || (PORT.test(port) && number > 0 && number <= 65535);
  return more.length === 0 && fits && name.split(".").every((label) => LABEL.test(label));
}

/** The first part is a host when no part of a path could be it. */
const isHostPart = (first: string) => first === "localhost" || /[.:A-Z]/u.test(first);

function isName(name: string): boolean {
  if (name.length > LONGEST || ID.test(name)) return false;
  const [first = "", ...rest] = name.split("/");
  const host = rest.length > 0 && isHostPart(first) ? first : null;
  const path = host === null ? [first, ...rest] : rest;
  return (host === null || isHost(host)) && path.every((part) => PART.test(part));
}

/** Whether `text` is `[host[:port]/]path[:tag][@digest]`. A name with a user and a password
 * in it does not fit. */
export function isImageReference(text: string): boolean {
  const at = text.indexOf("@");
  if (at >= 0 && !DIGEST.test(text.slice(at + 1))) return false;
  const named = at < 0 ? text : text.slice(0, at);
  const colon = named.indexOf(":", named.lastIndexOf("/") + 1);
  if (colon < 0) return isName(named);
  return isName(named.slice(0, colon)) && TAG.test(named.slice(colon + 1));
}

/** An engine that an image can be pulled into. */
export type PullEngine = {
  key: string;
  daemon: string | null;
  engine: string;
  label: string;
  /** Why it cannot pull, or "". */
  missing: string;
};

/** The engines of the last list that answered, in the order of the sidebar. */
export function pullEngines(
  daemons: DaemonContainers[],
  groups: Group[],
  hostName: (group: Group) => string,
): PullEngine[] {
  return placed(daemons, groups).flatMap(({ row, group }) =>
    row.engines.flatMap((one) => {
      const { id, state, kind } = one;
      if (id === null || state !== "ready") return [];
      const host = group === null ? "" : `${hostName(group)} ${daemonNameOf(group)}`.trim();
      const { name, system } = KINDS[kind];
      return [
        {
          key: `${row.daemon ?? ""}/${id}`,
          daemon: row.daemon,
          engine: id,
          label: [host, `${name} ${system}`].filter(Boolean).join(" · "),
          missing: programOf(daemons, row.daemon, id) ?? "",
        },
      ];
    }),
  );
}

const SILENT = "This engine does not answer.";
const noEngine = (): PullEngine | null => null;

type Pulling = {
  reference: string;
  chosen: PullEngine | null;
  engines(): PullEngine[];
  picked(): PullEngine | null;
  choose(): void;
};

type Listed = { daemons: DaemonContainers[] };

export function wbContainersPull() {
  return component([], {
    pullOpen: false,
    reference: "",
    /** The engine that the select shows. It stays when a list does not have it. */
    chosen: noEngine(),
    daemons: [] as DaemonContainers[],

    listed(this: Pulling & { daemons: DaemonContainers[] }, { daemons }: Listed) {
      this.daemons = daemons;
      this.choose();
    },
    /** The first engine, until the operator picks one. */
    choose(this: Pulling) {
      this.chosen ??= this.engines()[0] ?? null;
    },
    openDialog(this: AlpineMagics & Pulling & { pullOpen: boolean }) {
      this.reference = "";
      this.choose();
      this.pullOpen = true;
      void this.$nextTick(() => this.$refs["pullReference"]?.focus());
    },
    close() {
      this.pullOpen = false;
    },
    engines(this: AlpineMagics & { daemons: DaemonContainers[]; chosen: PullEngine | null }) {
      const { projects } = this.$store;
      const hostName = (group: Group) =>
        projects.groupHostPrefix(group) + projects.groupLabel(group);
      const all = pullEngines(this.daemons, projects.fleetGroups(), hostName);
      const { chosen } = this;
      const isLost = chosen !== null && all.every(({ key }) => key !== chosen.key);
      return isLost ? [...all, { ...chosen, missing: SILENT }] : all;
    },
    picked(this: Pulling) {
      return this.engines().find(({ key }) => key === this.chosen?.key) ?? null;
    },
    pickedKey(this: Pulling) {
      return this.picked()?.key ?? "";
    },
    pick(this: Pulling, key: string) {
      this.chosen = this.engines().find((one) => one.key === key) ?? this.chosen;
    },
    severalEngines(this: Pulling) {
      return this.engines().length > 1;
    },
    /** What was pasted can have spaces around it. */
    named() {
      return this.reference.trim();
    },
    valid() {
      return isImageReference(this.named());
    },
    refused() {
      return this.named() !== "" && !this.valid();
    },
    missing(this: Pulling) {
      return this.picked()?.missing ?? "No engine answers.";
    },
    pullOff(this: Pulling & { valid(): boolean }) {
      const engine = this.picked();
      return !this.valid() || engine === null || engine.missing !== "";
    },
    pull(this: Pulling & { pullOff(): boolean; named(): string; close(): void }) {
      const picked = this.picked();
      if (this.pullOff() || picked === null) return;
      const { daemon, engine } = picked;
      this.close();
      const target = { daemon, engine, reference: this.named() };
      sendDocument(document, "workbench:containers-pull", target);
    },
  });
}
