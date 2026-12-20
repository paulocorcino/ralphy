import { desk, PreviewSocket, sessions, showRun, updateDesk } from "./desk.ts";
import {
  assignReady,
  entries,
  files,
  head,
  issues,
  labels,
  progress,
  project,
  repos,
  since,
  snapshot,
} from "./sample.ts";

const identity = { name: "Atlas", avatar: "A" };
let run = snapshot(72, "executing");
const routes = new Map<string, object>(
  Object.entries({
    identity,
    repos,
    sessions,
    desk,
    session: { authed: true, policy: "localhost", password: false, plain_http: false },
    "setup/status": { pending: false, next_step: null, this_page_has_setup: false },
    "device/facts": {},
    "device/stall": {},
    fleet: { repos: [], peers: [] },
    neighbors: { neighbors: [] },
    attention: { requests: [] },
    quota: { enabled: false, agents: [] },
    agents: [
      {
        id: "codex",
        label: "Codex",
        accelerator: "c",
        available: true,
        mark: { monogram: "C" },
        reason: null,
      },
    ],
    release: {
      current: "dev",
      channel: "rc",
      standing: "current",
      severity: "none",
      latest: null,
      gap: [],
      disabled: false,
      can_update: false,
    },
    "audit/logins/notices": { notices: [] },
    "audit/devices": { devices: [] },
    "audit/events": { events: [] },
    about: { name: "Ralphy", version: "Motion preview", license: "", repository: "", creator: "" },
    "security/state": {
      password_set: false,
      token_set: false,
      totp_enrolled: false,
      require_login: false,
      remote_images: false,
      web_content: false,
      neighbor_warning: false,
    },
    "desk/history": [],
  }),
);

export function attention(done: boolean) {
  const request = {
    kind: "console-done",
    id: "console:2",
    repo: project,
    console: "2",
    vendor: "console",
    detail: "4 tests passed",
    since: since(1),
    dismissable: true,
  };
  routes.set("attention", { requests: done ? [request] : [] });
  window.dispatchEvent(new CustomEvent("workbench:attention-reread"));
}

export function advance(active: number, state: string) {
  progress(active);
  showRun(active, state);
  run = snapshot(active, state);
  window.dispatchEvent(new CustomEvent("workbench:runs-dirty"));
}

export function changeLabel(on: boolean) {
  assignReady(on);
  window.dispatchEvent(
    new CustomEvent("workbench:board-refresh", { detail: { trigger: "label" } }),
  );
}

function content(path: string) {
  if (path !== ".ralphy/plan.md") return files.get(path) ?? "";
  const active = run.phase.active;
  const issue = issues.find((row) => row.number === active);
  return (
    "## Approach\n\n" +
    issue?.body +
    "\n\n## Steps\n\n" +
    run.plan.steps.map((step) => "- [ ] " + step.text).join("\n") +
    "\n\n<!-- ralphy-plan: issue=" +
    active +
    " -->"
  );
}

const sync = { sync: { head, tracking: { ahead: 1, behind: 0, upstream: "origin/main" } } };
const changes = ["src/export.rs", "tests/export.rs", "docs/export.md"].map((path, i) => ({
  path,
  original_path: null,
  status: i === 1 ? "added" : "modified",
  index_status: i === 1 ? "added" : null,
  worktree_status: i === 1 ? null : "modified",
}));
const ok = { status: "ok" };
const refused = { status: "error", message: "This action is unavailable in the motion preview." };
type Payload = { repo: string; path: string; number: number; label: string; op: string };

function command(verb: string, payload: Payload) {
  const { repo, path, number, label, op } = payload;
  const issue = issues.find((row) => row.number === number);
  switch (verb) {
    case "config.get":
      return { ...ok, config: {} };
    case "blob.read":
      return { ...ok, blob: { status: "present", content: files.get(path)?.split("\n")[0] } };
    case "tree.list":
      return { ...ok, entries: entries(path) };
    case "file.read":
      return { ...ok, content: content(path), encoding: "utf-8", bom: false };
    case "runs.list":
      return { ...ok, runs: repo === project ? [run] : [] };
    case "board.list":
      return { ...ok, board: { issues: repo === project ? issues : [], labels } };
    case "issue.show":
      return { ...ok, issue };
    case "label.set":
      if (!issue) return refused;
      issue.labels = issue.labels.filter((name) => name !== label);
      if (op === "add") issue.labels.push(label);
      return ok;
    case "changes.list":
      return { ...ok, changes: { changes: repo === project ? changes : [] } };
    case "sync.status":
      return { ...ok, sync };
    case "worktree.list":
      return {
        ...ok,
        checkouts: {
          primary: "/work/" + repo,
          worktrees: [],
          trees: [
            {
              kind: "primary",
              branch: "main",
              path: "/work/" + repo,
              origins: [],
              state: "not-agent",
              outside_root: false,
            },
          ],
        },
      };
    case "vault.state":
      return { ...ok, state: "none", tracked: false, warnings: [] };
    default:
      return refused;
  }
}

// The iframe has an opaque origin. Even the page's saved view lasts only for this preview.
for (const key of ["localStorage", "sessionStorage"]) {
  const values = new Map<string, string>();
  Object.defineProperty(window, key, {
    value: {
      getItem: (k: string) => values.get(k) ?? null,
      setItem: (k: string, v: string) => values.set(k, v),
      removeItem: (k: string) => values.delete(k),
    },
  });
}
// Test notifications stay inside the preview, including the permission choice.
Object.defineProperty(window, "Notification", {
  value: class {
    static permission = "granted";
    close() {}
  },
});
Object.defineProperty(window, "WebSocket", { value: PreviewSocket });
window.fetch = async (input, init) => {
  const route = String(input)
    .split("?")[0]
    .replace(/^\/api\//, "");
  if (route === "command") {
    const { verb, payload } = JSON.parse(String(init?.body));
    return Response.json(command(verb, payload));
  }
  if (route === "desk" && init?.method === "PUT") {
    return Response.json(updateDesk(JSON.parse(String(init.body)).changes));
  }
  if (route === "attention/dismiss") {
    routes.set("attention", { requests: [] });
    return Response.json({ dismissed: true });
  }
  const value = routes.get(route);
  if (value && (!init?.method || init.method === "GET" || route.startsWith("device/"))) {
    return Response.json(value);
  }
  return Response.json({ error: refused.message }, { status: 404 });
};
