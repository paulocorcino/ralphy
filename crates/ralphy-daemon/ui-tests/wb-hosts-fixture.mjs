// The Hosts dialog with a fake daemon, for the tests of the dialog and of its question about
// open consoles.
import { loadComponent } from "./harness.mjs";

const ALIASES = [
  { alias: "svrapp", hostname: "10.0.0.5", user: "deploy", port: 2222 },
  { alias: "web", hostname: "web.lan", user: "me", port: 22 },
];

export const VPS_ID = "01TUNNELPEER0000000000000A";
export const line = (o) => JSON.stringify(o) + "\n";

// `state` is the scope the dialog's code sees; `shell` is the shell() object
// around it, where a test sets the fleet and reads what a shell() method did.
export function dialog(opts = {}) {
  // No DOM here: the scroll to an opened row is checked in the browser.
  const { scope: state, data, shell, window } = loadComponent(
    "wbHostsDialog",
    Object.assign({ magics: { $nextTick: () => {} } }, opts),
  );
  const calls = [];
  const replies = { "host.aliases": { status: "ok", aliases: ALIASES } };
  const scripts = {};
  window.WBDaemon = {
    observe: (verb, payload) => {
      calls.push({ verb, payload });
      return Promise.resolve(replies[verb] || { status: "ok" });
    },
    spawn: (verb, payload, onStatus) => {
      calls.push({ verb, payload });
      for (const st of scripts[verb] || []) onStatus(st);
      return 1;
    },
  };
  const reloads = [];
  shell.$store.projects.loadRepos = () => {
    reloads.push(1);
    shell.$store.projects.setProjects([{ key: VPS_ID + "/me/app", slug: "me/app", path: "/srv/app", daemon: VPS_ID }]);
    shell.$store.projects.fleetPeers = [
      { daemon_id: VPS_ID, name: "vps", environment: "Linux", state: "reachable", tunnel: true },
    ];
  };
  const verbs = () => calls.map((c) => c.verb);
  return { state, data, shell, window, calls, replies, scripts, reloads, verbs };
}

export const tick = () => new Promise((resolve) => { setTimeout(resolve, 0); });
