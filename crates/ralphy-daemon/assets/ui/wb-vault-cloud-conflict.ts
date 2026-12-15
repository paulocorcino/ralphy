/* ---------------------------------------------------------------------------
   The cloud conflict card in the body of the vault modal: two computers sent
   the vault from one parent, and the operator keeps one version. The cloud
   row of the foot is `wb-vault-cloud.ts`. `main.ts` registers the component.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { CloudVersion } from "./wb-vault-cloud.ts";

export function wbVaultCloudConflict() {
  return component([], {
    blocked() {
      return this.$store.vault.busy;
    },

    conflicted() {
      return this.$store.vault.cloud.conflict.length > 1;
    },

    versions() {
      return this.$store.vault.cloud.conflict;
    },

    versionText(item: CloudVersion) {
      const at = Date.parse(item.created);
      const when = Number.isNaN(at) ? "" : ` on ${new Date(at).toLocaleString()}`;
      return `${item.host || "Another computer"}${when}`;
    },

    async keep(item: CloudVersion) {
      const go = await this.$store.modals.askConfirm({
        title: "Keep this version",
        message:
          `Keep the version of ${this.versionText(item)}? ` +
          "The other version is deleted from the cloud space.",
        confirmLabel: "Keep this version",
        danger: true,
      });
      if (!go) return;
      await this.$store.vault.requestReply("vault.cloud.pick", { version: item.version });
    },
  });
}
