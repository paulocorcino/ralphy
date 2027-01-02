// The Alpine components the test pages build, split out of harness.mjs (ADR-0022).
import { wbPalette as palette } from "../assets/ui/wb-palette.ts";
import { wbHelp as help } from "../assets/ui/wb-help.ts";
import { hostsDialog } from "../assets/ui/wb-hosts-dialog.ts";
import { settingsDialog } from "../assets/ui/wb-settings-dialog.ts";
import { devices } from "../assets/ui/wb-devices.ts";
import { telegramSetup } from "../assets/ui/wb-telegram-setup.ts";
import { quotaSetting } from "../assets/ui/wb-quota-setting.ts";
import { wbContainers } from "../assets/ui/wb-containers.ts";
import { wbContainersDetail } from "../assets/ui/wb-containers-detail.ts";
import { wbContainersLogs } from "../assets/ui/wb-containers-logs.ts";
import { wbContainersObjectDetail } from "../assets/ui/wb-containers-object-detail.ts";
import { wbContainersObjects } from "../assets/ui/wb-containers-objects.ts";
import { wbContainersOrigin } from "../assets/ui/wb-containers-origin.ts";
import { wbContainersPull } from "../assets/ui/wb-containers-pull.ts";
import { containersRail } from "../assets/ui/wb-containers-rail.ts";
import { wbContainersSeveral } from "../assets/ui/wb-containers-several.ts";
import { wbContainersRemoving } from "../assets/ui/wb-containers-removing.ts";
import { wbContainersRemoval } from "../assets/ui/wb-containers-removal.ts";
import { containersSetting } from "../assets/ui/wb-containers-setting.ts";
import { wbContainersStats } from "../assets/ui/wb-containers-stats.ts";
import { automaticSleep } from "../assets/ui/wb-automatic-sleep.ts";
import { automaticStart } from "../assets/ui/wb-automatic-start.ts";
import { idleAgents } from "../assets/ui/wb-idle-agents.ts";
import { securityDialog } from "../assets/ui/wb-security-dialog.ts";
import { releaseDialogs } from "../assets/ui/wb-release-dialogs.ts";
import { addProjectDialog } from "../assets/ui/wb-add-project-dialog.ts";
import { wbColumns } from "../assets/ui/wb-consoles-tab.ts";
import { wbConsoleMenus } from "../assets/ui/wb-consoles-tab-menus.ts";
import { wbConsoleMenu } from "../assets/ui/wb-console-menu.ts";
import { wbConsoleTabMenu } from "../assets/ui/wb-console-tabs.ts";
import { wbFiles } from "../assets/ui/wb-files.ts";
import { wbMoveDialog } from "../assets/ui/wb-move-dialog.ts";
import { wbUploadDialog } from "../assets/ui/wb-files-upload.ts";
import { wbPropertiesDialog } from "../assets/ui/wb-properties-dialog.ts";
import { wbRuns } from "../assets/ui/wb-runs-panel.ts";
import { wbBoard } from "../assets/ui/wb-board.ts";
import { wbSpend } from "../assets/ui/wb-spend-panel.ts";
import { wbResources } from "../assets/ui/wb-resources.ts";
import { wbResourcesPorts } from "../assets/ui/wb-resources-ports.ts";
import { wbResourcesTop } from "../assets/ui/wb-resources-top.ts";
import { wbChanges } from "../assets/ui/wb-changes-panel.ts";
import { wbBranchDialog } from "../assets/ui/wb-branch-dialog.ts";
import { wbWorktreesDialog } from "../assets/ui/wb-worktrees-dialog.ts";
import { cloudRestore } from "../assets/ui/wb-cloud-restore.ts";
import { wbVaultDialog } from "../assets/ui/wb-vault-dialog.ts";
import { wbVaultPassword } from "../assets/ui/wb-vault-password.ts";
import { wbVaultConflict } from "../assets/ui/wb-vault-conflict.ts";
import { wbVaultEntries } from "../assets/ui/wb-vault-entries.ts";
import { wbVaultOutside } from "../assets/ui/wb-vault-outside.ts";
import { wbVaultRestore } from "../assets/ui/wb-vault-restore.ts";
import { wbVaultView } from "../assets/ui/wb-vault-view.ts";
import { wbVaultSecrets } from "../assets/ui/wb-vault-secrets.ts";
import { wbVaultCloud } from "../assets/ui/wb-vault-cloud.ts";
import { wbVaultCloudConflict } from "../assets/ui/wb-vault-cloud-conflict.ts";
import { wbVaultUses } from "../assets/ui/wb-vault-uses.ts";
import { wbVaultProfiles } from "../assets/ui/wb-vault-profiles.ts";
import { wbVaultCommand } from "../assets/ui/wb-vault-command.ts";
import { wbAccount } from "../assets/ui/wb-account.ts";
import { wbLogin } from "../assets/ui/wb-login.ts";

// The Alpine components, by the name the markup gives `x-data`: `loadComponent`
// builds each from its module's export (ADR-0073 D3, ADR-0075 D7).
export const MODULE_COMPONENTS = {
  wbPalette: palette,
  wbHelp: help,
  wbHostsDialog: hostsDialog,
  wbSettingsDialog: settingsDialog,
  wbDevices: devices,
  wbTelegramSetup: telegramSetup,
  wbQuotaSetting: quotaSetting,
  wbContainers,
  wbContainersDetail,
  wbContainersLogs,
  wbContainersObjectDetail,
  wbContainersObjects,
  wbContainersOrigin,
  wbContainersPull,
  wbContainersRail: containersRail,
  wbContainersRemoval,
  wbContainersRemoving,
  wbContainersSeveral,
  wbContainersSetting: containersSetting,
  wbContainersStats,
  wbAutomaticSleep: automaticSleep,
  wbAutomaticStart: automaticStart,
  wbIdleAgents: idleAgents,
  wbSecurityDialog: securityDialog,
  wbReleaseDialogs: releaseDialogs,
  wbAddProjectDialog: addProjectDialog,
  wbConsoleMenus,
  wbConsoleMenu,
  wbColumns,
  wbConsoleTabMenu,
  wbFiles,
  wbMoveDialog,
  wbUploadDialog,
  wbPropertiesDialog,
  wbRuns,
  wbBoard,
  wbChanges,
  wbBranchDialog,
  wbWorktreesDialog,
  wbVaultDialog,
  wbCloudRestore: cloudRestore,
  wbVaultPassword,
  wbVaultEntries,
  wbVaultSecrets,
  wbVaultUses,
  wbVaultProfiles,
  wbVaultCommand,
  wbVaultCloud,
  wbVaultCloudConflict,
  wbVaultOutside,
  wbVaultView,
  wbVaultRestore,
  wbVaultConflict,
  wbSpend,
  wbResources,
  wbResourcesTop,
  wbResourcesPorts,
  wbAccount,
  wbLogin,
};
