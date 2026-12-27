// The ambient types of a session row of `/api/sessions`. The page
// instances, the event maps and the daemon replies are in `globals.d.ts`.

/** A live session of `/api/sessions` (the daemon's `HostedSessionInfo`). */
type HostedSession = {
  id: number;
  repo: string;
  agent: string;
  /** `agent` or `console`. */
  kind: string;
  started_at: number;
  daemon_id: string;
  environment: string;
  name?: string;
  /** The worktree; absent on the primary tree. */
  checkout?: string;
  /** The desk record the session serves. */
  record?: string;
  /** The agent's own state, from its hooks. */
  agent_state?: AgentStateBlock;
  /** The console's processes; absent for a console with no container. */
  processes?: ProcessSummary;
  /** Whether the console offers Deactivate now; absent when it offers none. */
  deactivation?: Deactivation;
  /** What the automatic sleep does with the console; absent while it is off. */
  automatic_sleep?: AutomaticSleep;
  /** A shell in a container: it ends with its page, and the desk never keeps it. */
  ephemeral?: boolean;
};

/** When the daemon puts the console to sleep, in Unix seconds, or what holds it. */
type AutomaticSleep = { at: number } | { held: IdleBlocker };
type IdleBlocker =
  | "always_on"
  | "conversation_ends"
  | "working"
  | "waiting"
  | "unknown_state"
  | "work_processes"
  | "scheduled_tasks"
  | "open_request"
  | "unsent_text";

/** The daemon's `Deactivation`: ready, with what the page asks about first,
 * or blocked, with why. */
type Deactivation =
  | { offer: "ready"; ask?: AskFirst[] }
  | { offer: "blocked"; why: DeactivateBlocked };
/** What a deactivation may lose. */
type AskFirst =
  | "conversation_ends"
  | "working"
  | "waiting"
  | "work_processes"
  | "scheduled_tasks"
  | "unknown_state";
/** Why a console cannot be deactivated now. `cannot_continue` comes only
 * from a peer on an older build. */
type DeactivateBlocked = "cannot_continue" | "starting";
/** What a click on an inactive console does: continue its conversation or start new. */
type MainAction = "continue" | "start_new";
/** `idle_minutes` is there when the automatic sleep ended the console. */
type MainActionReply = { action: MainAction; idle_minutes?: number };

/**
 * What the hosting daemon can tell about a console's processes. A number is
 * bytes, milliseconds or Unix seconds; `null` is unknown, never zero.
 */
type ProcessSummary = {
  mode: "job" | "cgroup" | "process-group";
  count: number;
  /** Whether every process of the console is in its container. */
  complete: boolean;
  /** Whether the container reports each process. */
  per_process: boolean;
  memory: number | null;
  commit: number | null;
  cpu_ms: number | null;
  work: number | null;
  last_activity: number | null;
  read_at: number;
};

/**
 * The agent's block on a session row. A console whose hooks sent nothing has
 * `source: "silent"`, a `reason`, and no `state`. A console launched with no
 * state source on purpose has `source: "none"` and a `reason`.
 */
type AgentStateBlock = {
  state?: string;
  source?: "silent" | "none";
  reason?: string;
  since: string;
  detail?: string;
  /** The model the agent named, when it names one. */
  model?: string;
  /** The tool the agent runs now. */
  tool?: string;
  /** The number of background tasks; absent when none. */
  background?: number;
  /** How many of `background` are subagents; the rest are shells. */
  background_subagents?: number;
  /** Only the background tasks work: the lead's turn ended. */
  only_background?: boolean;
  /** Why the last turn failed, on a `done`. */
  stopped?: "limit" | "error";
  /** When the usage limit resets (RFC 3339, UTC), when the vendor says it. */
  resets_at?: string;
};
