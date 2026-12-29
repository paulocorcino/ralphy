// The entry module of `detached-resources.html` (ADR-0075 D5): the Resources
// tab of one machine in its own window (ADR-0107 D14). It reads the machine
// from its URL and holds its own socket, so it keeps updating while the main
// window is used. It writes nothing of the desk.
// oxlint-disable-next-line import/no-named-as-default -- one vendor object under both names
import Alpine from "./vendor/alpine.esm.js";
import { createDaemon } from "./wb-daemon.ts";
import { createMessages } from "./wb-messages.ts";
import { liveChartDeps } from "./wb-chart.ts";
import { machineStore } from "./wb-machine-store.ts";
import { wbResources } from "./wb-resources.ts";
import { rememberView, windowMachine, windowView } from "./wb-resources-window.ts";
import type { MachineView } from "./wb-resources-window.ts";
import { wbResourcesPorts } from "./wb-resources-ports.ts";
import { wbResourcesTop } from "./wb-resources-top.ts";
import { textDirective } from "./wb-text.ts";

window.Alpine = Alpine;
// The door for operator messages: this page has no shell, so the dialog and
// the toast are the DOM ones.
const messages = createMessages(window, document);
// This window's own door to the daemon, and so its own socket.
window.WBDaemon = createDaemon(window, document, location, { messages });
// The load of each machine; the tab opens its meter channel.
Alpine.store("machine", machineStore({ messages }));
const key = windowMachine(location.search);
const own = {
  key,
  view: windowView(location.search),
  chose: (view: MachineView) => {
    rememberView(window, key, view);
  },
};
Alpine.data("wbResources", () => wbResources(liveChartDeps, own));
Alpine.data("wbResourcesTop", wbResourcesTop);
Alpine.data("wbResourcesPorts", wbResourcesPorts);
Alpine.directive("text", textDirective);
Alpine.start();
