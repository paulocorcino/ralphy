/* ---------------------------------------------------------------------------
   The entry module of `index.html` (ADR-0075 D5): the page's one module tag.

   It imports the parts of the page, registers each Alpine component and
   directive, and starts Alpine once. A module tag runs after the classic
   vendor scripts, so every vendor name is in place when Alpine starts.
   --------------------------------------------------------------------------- */
// oxlint-disable-next-line import/no-named-as-default -- one vendor object under both names
import Alpine from "./vendor/alpine.esm.js";
// In the order of the page's old module tags. The two bare imports set the
// `window` names `app.ts` and browser checks read (D9): not dead code.
import { devices } from "./wb-devices.ts";
import { telegramSetup } from "./wb-telegram-setup.ts";
import { cloudStorage } from "./wb-cloud-storage.ts";
import { cloudRestore } from "./wb-cloud-restore.ts";
import { quotaSetting } from "./wb-quota-setting.ts";
import { wbContainers } from "./wb-containers.ts";
import { wbContainersDetail } from "./wb-containers-detail.ts";
import { wbContainersLogs } from "./wb-containers-logs.ts";
import { wbContainersObjectDetail } from "./wb-containers-object-detail.ts";
import { wbContainersObjects } from "./wb-containers-objects.ts";
import { wbContainersOrigin } from "./wb-containers-origin.ts";
import { wbContainersPull } from "./wb-containers-pull.ts";
import { containersRail } from "./wb-containers-rail.ts";
import { wbContainersRemoving } from "./wb-containers-removing.ts";
import { wbContainersRemoval } from "./wb-containers-removal.ts";
import { wbContainersSeveral } from "./wb-containers-several.ts";
import { containerTicksStore } from "./wb-containers-ticks-store.ts";
import { containersSetting } from "./wb-containers-setting.ts";
import { wbContainersStats } from "./wb-containers-stats.ts";
import { automaticSleep } from "./wb-automatic-sleep.ts";
import { automaticStart } from "./wb-automatic-start.ts";
import { idleAgents } from "./wb-idle-agents.ts";
import { settingsDialog } from "./wb-settings-dialog.ts";
import "./wb-kanban.ts";
import "./wb-spend.ts";
import { releaseDialogs } from "./wb-release-dialogs.ts";
import { hostsDialog } from "./wb-hosts-dialog.ts";
import { hostUpdatesStore } from "./wb-host-updates-store.ts";
import { addProjectDialog } from "./wb-add-project-dialog.ts";
import { securityDialog } from "./wb-security-dialog.ts";
import { wbColumns } from "./wb-consoles-tab.ts";
import { wbConsoleMenus } from "./wb-consoles-tab-menus.ts";
import { wbConsoleMenu } from "./wb-console-menu.ts";
import { wbConsoleTabMenu } from "./wb-console-tabs.ts";
import { wbFiles } from "./wb-files.ts";
import { wbMoveDialog } from "./wb-move-dialog.ts";
import { wbUploadDialog } from "./wb-files-upload.ts";
import { wbPropertiesDialog } from "./wb-properties-dialog.ts";
import { wbRuns } from "./wb-runs-panel.ts";
import { wbBoard } from "./wb-board.ts";
import { wbChanges } from "./wb-changes-panel.ts";
import { wbBranchDialog } from "./wb-branch-dialog.ts";
import { wbWorktreesDialog } from "./wb-worktrees-dialog.ts";
import { wbVaultDialog } from "./wb-vault-dialog.ts";
import { wbVaultPassword } from "./wb-vault-password.ts";
import { wbVaultConflict } from "./wb-vault-conflict.ts";
import { wbVaultEntries } from "./wb-vault-entries.ts";
import { wbVaultOutside } from "./wb-vault-outside.ts";
import { wbVaultRestore } from "./wb-vault-restore.ts";
import { wbVaultView } from "./wb-vault-view.ts";
import { wbVaultSecrets } from "./wb-vault-secrets.ts";
import { wbVaultCloud } from "./wb-vault-cloud.ts";
import { wbVaultCloudConflict } from "./wb-vault-cloud-conflict.ts";
import { wbVaultUses } from "./wb-vault-uses.ts";
import { wbVaultProfiles } from "./wb-vault-profiles.ts";
import { wbVaultCommand } from "./wb-vault-command.ts";
import { wbPalette } from "./wb-palette.ts";
import { wbHelp } from "./wb-help.ts";
import { wbSpend } from "./wb-spend-panel.ts";
import { wbResources } from "./wb-resources.ts";
import { wbResourcesPorts } from "./wb-resources-ports.ts";
import { wbResourcesTop } from "./wb-resources-top.ts";
import { wbAccount } from "./wb-account.ts";
import { wbLogin } from "./wb-login.ts";
import { wbAttention } from "./wb-attention.ts";
import { wbConsolesView } from "./wb-consoles-view.ts";
import { wbLoginNotice } from "./wb-login-notice.ts";
import { wbNeighborBar } from "./wb-neighbor-bar.ts";
import { wbLoginNeighbors } from "./wb-login-neighbors.ts";
import { wbSetup } from "./wb-setup.ts";
import { wbSetupBar } from "./wb-setup-bar.ts";
import { createDaemon } from "./wb-daemon.ts";
import { startPresence } from "./wb-presence.ts";
import { WBDevice } from "./wb-device.ts";
import { createViewer } from "./wb-file-viewer.ts";
import { wireDiagramZoom } from "./wb-zoom-overlay.ts";
import { createNotes } from "./wb-notes.ts";
import { createConsole } from "./wb-console.ts";
import { createMessages } from "./wb-messages.ts";
import { createStack, createGestures } from "./wb-stage-stack.ts";
import { shell } from "./app.ts";
import { wire } from "./wb-wire.ts";
import { wireArrowKeys } from "./wb-arrow-keys.ts";
import { wireCommands } from "./wb-commands.ts";
import { iconDirective } from "./wb-icon.ts";
import { textDirective } from "./wb-text.ts";
import { projectsStore } from "./wb-projects-store.ts";
import { connectionStore } from "./wb-connection-store.ts";
import { runsStore } from "./wb-runs-store.ts";
import { boardStore } from "./wb-board-store.ts";
import { checkoutsStore } from "./wb-checkouts-store.ts";
import { releaseStore } from "./wb-release-store.ts";
import { modalsStore } from "./wb-modals-store.ts";
import { tabsStore } from "./wb-tabs-store.ts";
import { uploadsStore } from "./wb-uploads-store.ts";
import { vaultStore } from "./wb-vault-store.ts";
import { machineStore } from "./wb-machine-store.ts";

window.Alpine = Alpine;
// The door for operator messages first: the consoles, the cards and the
// modules after them tell the operator through it. Its flash and its Alpine
// confirm reach the store `modals` at each call, so the store may be
// registered later.
const messages = createMessages(window, document);
// The z stack and the gestures, once for this document: the consoles and the
// cards share them.
const stack = createStack(document);
const gestures = createGestures();
// The consoles, before `wire`: `app.ts` and the markup read `WBConsole`.
// Creating them starts the desk read; `boot` comes once Alpine has started.
window.WBConsole = createConsole(window, document, location, { messages, stack, gestures });
// The daemon door and the device facts, before `wire`: `app.ts` reads
// `WBDaemon`, and the facts go out once per page load.
window.WBDaemon = createDaemon(window, document, location, { messages });
WBDevice.report(window);
// The operator's presence rides the daemon's `/ws` socket, which the store
// `connection` opens.
const daemon = window.WBDaemon;
startPresence(window, document, { send: daemon.reportPresence, onOpen: daemon.onPresenceOpen });
// The file pane, before `wire`: `app.ts` reads `WBViewer`.
window.WBViewer = createViewer(window, document, { messages });
wireDiagramZoom(window, document);
// The note cards, before `wire`: `wb-console.ts` reads `WBNotes` inside functions.
window.WBNotes = createNotes(window, document, {
  console: window.WBConsole,
  messages,
  stack,
  gestures,
});
// `wire` hands back the detached file windows: the store `connection` asks
// them about unsaved work before a build reload, and the store `tabs` hands
// them a file it detaches.
const detached = wire(window, document, { messages });
wireArrowKeys(document);
// The page shortcuts: one listener for the list of commands.
wireCommands(document, (fromTerminal) =>
  Alpine.store("modals").consoleShortcutsBlocked(fromTerminal),
);
Alpine.directive("icon", iconDirective);
Alpine.directive("text", textDirective);
// The modal stack, the confirm, the prompt and the flash line, first: the
// door and every store and component after it flash and ask through it. It
// has no `init`, and it never calls the door.
Alpine.store("modals", modalsStore({ messages }));
// The open project, the fleet, the agents and the live sessions, before the
// components that read them (ADR-0073 D6); its `init` reads the projects and
// the agents, and starts the peer read.
Alpine.store("projects", projectsStore({ messages }));
// The session, the presence socket and the write locks; its `init` reads the
// session, opens the presence socket and starts the presence clock.
Alpine.store("connection", connectionStore({ messages, detached }));
// The runs of each project; its `init` hears the open project change.
Alpine.store("runs", runsStore({ messages }));
// The board's issues of each project; the board component reads them.
Alpine.store("board", boardStore({ messages }));
// The selected checkout of each project; its `init` takes the `unknown
// checkout` hook and the desk's checkouts once the desk lands.
Alpine.store("checkouts", checkoutsStore({ messages }));
// The release view; its `init` reads it and hears the tab come back.
Alpine.store("release", releaseStore({ messages }));
// The canvas tabs, the slot and the split; its `init` hears a component ask
// for a tab. `detachFile` watches a popup through the detached file windows.
Alpine.store("tabs", tabsStore({ messages, detached }));
// The files the operator uploads; the upload dialog adds them, and the card
// at the bottom of the files panel shows them.
Alpine.store("uploads", uploadsStore({ messages }));
// The vault of the open checkout; the vault button and modal read it.
Alpine.store("vault", vaultStore({ messages }));
// The load of each machine; the first header meter opens its one channel.
Alpine.store("machine", machineStore({ messages }));
// The updates of hosts, which the daemon does.
Alpine.store("hostUpdates", hostUpdatesStore());
// The ticked rows of the Containers tab: its lists and its bar read them.
Alpine.store("containerTicks", containerTicksStore());
// Each name is the `x-data` of one element in `index.html`.
Alpine.data("shell", shell);
Alpine.data("wbSettingsDialog", settingsDialog);
// The devices body is built only while its section is open, so it reads the log at each opening,
// never at page load.
Alpine.data("wbDevices", devices);
// The Telegram body is built only while its section is open, so its password field never sits in a
// closed modal.
Alpine.data("wbTelegramSetup", telegramSetup);
Alpine.data("wbCloudStorage", cloudStorage);
Alpine.data("wbCloudRestore", cloudRestore);
Alpine.data("wbQuotaSetting", quotaSetting);
Alpine.data("wbContainers", wbContainers);
Alpine.data("wbContainersDetail", wbContainersDetail);
Alpine.data("wbContainersLogs", wbContainersLogs);
Alpine.data("wbContainersOrigin", wbContainersOrigin);
Alpine.data("wbContainersStats", wbContainersStats);
Alpine.data("wbContainersObjects", wbContainersObjects);
Alpine.data("wbContainersObjectDetail", wbContainersObjectDetail);
Alpine.data("wbContainersPull", wbContainersPull);
Alpine.data("wbContainersRail", containersRail);
Alpine.data("wbContainersRemoval", wbContainersRemoval);
Alpine.data("wbContainersRemoving", wbContainersRemoving);
Alpine.data("wbContainersSeveral", wbContainersSeveral);
Alpine.data("wbContainersSetting", containersSetting);
Alpine.data("wbAutomaticSleep", automaticSleep);
Alpine.data("wbAutomaticStart", automaticStart);
Alpine.data("wbIdleAgents", idleAgents);
Alpine.data("wbSecurityDialog", securityDialog);
Alpine.data("wbReleaseDialogs", releaseDialogs);
Alpine.data("wbAddProjectDialog", addProjectDialog);
Alpine.data("wbHostsDialog", hostsDialog);
Alpine.data("wbConsoleMenus", wbConsoleMenus);
Alpine.data("wbConsoleMenu", wbConsoleMenu);
Alpine.data("wbColumns", wbColumns);
Alpine.data("wbConsoleTabMenu", wbConsoleTabMenu);
Alpine.data("wbFiles", wbFiles);
Alpine.data("wbMoveDialog", wbMoveDialog);
Alpine.data("wbUploadDialog", wbUploadDialog);
Alpine.data("wbPropertiesDialog", wbPropertiesDialog);
Alpine.data("wbRuns", wbRuns);
Alpine.data("wbBoard", wbBoard);
Alpine.data("wbChanges", wbChanges);
Alpine.data("wbBranchDialog", wbBranchDialog);
Alpine.data("wbWorktreesDialog", wbWorktreesDialog);
Alpine.data("wbVaultDialog", wbVaultDialog);
Alpine.data("wbVaultPassword", wbVaultPassword);
Alpine.data("wbVaultEntries", wbVaultEntries);
Alpine.data("wbVaultSecrets", wbVaultSecrets);
Alpine.data("wbVaultUses", wbVaultUses);
Alpine.data("wbVaultProfiles", wbVaultProfiles);
Alpine.data("wbVaultCommand", wbVaultCommand);
Alpine.data("wbVaultCloud", wbVaultCloud);
Alpine.data("wbVaultCloudConflict", wbVaultCloudConflict);
Alpine.data("wbVaultOutside", wbVaultOutside);
Alpine.data("wbVaultView", wbVaultView);
Alpine.data("wbVaultRestore", wbVaultRestore);
Alpine.data("wbVaultConflict", wbVaultConflict);
Alpine.data("wbPalette", wbPalette);
Alpine.data("wbHelp", wbHelp);
Alpine.data("wbSpend", wbSpend);
Alpine.data("wbResources", wbResources);
Alpine.data("wbResourcesTop", wbResourcesTop);
Alpine.data("wbResourcesPorts", wbResourcesPorts);
Alpine.data("wbAccount", wbAccount);
Alpine.data("wbLogin", wbLogin);
Alpine.data("wbAttention", wbAttention);
Alpine.data("wbConsolesView", wbConsolesView);
Alpine.data("wbLoginNotice", wbLoginNotice);
Alpine.data("wbNeighborBar", wbNeighborBar);
Alpine.data("wbLoginNeighbors", wbLoginNeighbors);
Alpine.data("wbSetup", wbSetup);
Alpine.data("wbSetupBar", wbSetupBar);
Alpine.start();
// The consoles boot on a page whose shell Alpine has built (ADR-0075 D7).
window.WBConsole.boot();
