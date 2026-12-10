/* ---------------------------------------------------------------------------
   Restore and Restore to, in the vault modal: write the shown version of an
   entry back to the checkout (ADR-0092 D10). The daemon writes nothing until
   it was told twice: once to restore, and once more to replace a file that
   exists. Each time the reply says what it is waiting for, and this module
   asks the operator with the target path, and with the difference when a file
   would be replaced.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { parentRel } from "./wb-file-paths.ts";
import { formatBytes } from "./wb-properties-format.ts";
import { isRecord } from "./wb-vault-view.ts";

/** What replaces what when a restore writes over a file. */
export type Difference =
  | { kind: "text"; file: string; version: string }
  | {
      kind: "binary";
      file: { size: number; hash: string | null };
      version: { size: number; hash: string };
    };

/** What a `vault.restore` reply says happens next. */
export type RestoreAnswer =
  | { step: "written"; target: string }
  | { step: "confirm"; target: string }
  | { step: "overwrite"; target: string; difference: Difference | null };

// The most changed lines the second confirmation lists.
const SHOWN_LINES = 12;

function sideOf(raw: unknown): { size: number; hash: string | null } | null {
  if (!isRecord(raw) || typeof raw["size"] !== "number") return null;
  const hash = raw["hash"];
  return { size: raw["size"], hash: typeof hash === "string" ? hash : null };
}

function differenceOf(raw: unknown): Difference | null {
  if (!isRecord(raw)) return null;
  const { kind, file, version } = raw;
  if (kind === "text" && typeof file === "string" && typeof version === "string") {
    return { kind, file, version };
  }
  const was = sideOf(file);
  const now = sideOf(version);
  if (kind !== "binary" || was === null || now?.hash == null) return null;
  return { kind, file: was, version: { size: now.size, hash: now.hash } };
}

/** The answer a `vault.restore` reply holds; null for a reply with none. */
export function answerOf(reply: DaemonReply): RestoreAnswer | null {
  const fields: Record<string, unknown> = isRecord(reply) ? reply : {};
  const { target, ask, restored, difference } = fields;
  if (typeof target !== "string") return null;
  if (restored === true) return { step: "written", target };
  if (ask === "confirm") return { step: "confirm", target };
  if (ask !== "overwrite") return null;
  return { step: "overwrite", target, difference: differenceOf(difference) };
}

const linesOnlyIn = (text: string, other: string) => {
  const kept = new Set(other.split("\n"));
  return text.split("\n").filter((line) => line !== "" && !kept.has(line));
};

function textDifference(file: string, version: string): string {
  const lost = linesOnlyIn(file, version).map((line) => `- ${line}`);
  const added = linesOnlyIn(version, file).map((line) => `+ ${line}`);
  const all = [...lost, ...added];
  if (all.length === 0) return "Only the order of the lines or the line endings differ.";
  const more = all.length - SHOWN_LINES;
  const tail = more > 0 ? [`… and ${more} more changed lines`] : [];
  return [...all.slice(0, SHOWN_LINES), ...tail].join("\n");
}

/** The difference as the second confirmation shows it. */
export function differenceText(difference: Difference | null): string {
  if (difference === null) return "";
  if (difference.kind === "text") {
    return (
      "Lines marked - are in the file now and are lost. " +
      "Lines marked + come from this version.\n" +
      textDifference(difference.file, difference.version)
    );
  }
  const hash = difference.file.hash ?? "not read";
  return (
    `The file now: ${formatBytes(difference.file.size)}, hash ${hash}.\n` +
    `This version: ${formatBytes(difference.version.size)}, hash ${difference.version.hash}.`
  );
}

export function wbVaultRestore() {
  return component([], {
    done: "",
    error: "",
    // The hash of the version the last result belongs to.
    seen: "",

    shown() {
      return this.$store.vault.viewed !== null;
    },
    // Called by the markup's effect: a new version clears the last result.
    sync() {
      const hash = this.$store.vault.viewed?.hash ?? "";
      if (hash === this.seen) return;
      this.seen = hash;
      this.done = "";
      this.error = "";
    },

    restore() {
      return this.run();
    },
    async restoreTo() {
      const read = this.$store.vault.viewed;
      if (read === null) return;
      const typed = await this.$store.modals.askPrompt({
        title: "Restore to",
        message: "Write this version to another path in this checkout.",
        value: read.path,
        confirmLabel: "Restore",
      });
      const target = typed?.trim() ?? "";
      if (target !== "") await this.run(target);
    },

    // One request of the restore; null (and `error` set) when it failed.
    async send(extra: CommandPayload) {
      const reply = await this.$store.vault.call("vault.restore", extra);
      if (reply === null || WBFail.isError(reply)) {
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        return null;
      }
      return answerOf(reply);
    },
    async run(target?: string) {
      const read = this.$store.vault.viewed;
      if (read === null) return;
      this.done = "";
      this.error = "";
      const base = target === undefined ? { path: read.path } : { path: read.path, target };
      const asked = { ...base, hash: read.hash };
      const first = await this.send(asked);
      if (first?.step !== "confirm") {
        this.finish(first);
        return;
      }
      const message = `Restore “${read.path}” to “${first.target}”?`;
      const go = await this.$store.modals.askConfirm({
        title: "Restore",
        message,
        confirmLabel: "Restore",
      });
      if (!go) return;
      const second = await this.send({ ...asked, confirm: true });
      if (second?.step !== "overwrite") {
        this.finish(second);
        return;
      }
      const replace = await this.$store.modals.askConfirm({
        title: "Replace the file",
        message:
          `“${second.target}” exists. Restoring replaces it.\n` + differenceText(second.difference),
        confirmLabel: "Replace",
        danger: true,
      });
      if (replace) this.finish(await this.send({ ...asked, confirm: true, overwrite: true }));
    },
    finish(answer: RestoreAnswer | null) {
      if (answer === null) return;
      if (answer.step !== "written") {
        this.error = "The daemon did not write the file.";
        return;
      }
      this.done = `Restored to ${answer.target}.`;
      sendWindow(window, "workbench:tree-dirty", { rel: parentRel(answer.target) });
      void this.$store.vault.load();
    },
  });
}
