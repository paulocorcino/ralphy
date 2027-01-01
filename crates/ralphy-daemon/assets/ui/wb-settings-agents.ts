// The agent sections of the settings schema (`WB_SETTINGS` in wb-settings.ts): what each
// adapter reads from its own section of the project's settings.
import type { Section } from "./wb-settings.ts";

const EFFORTS = ["low", "medium", "high", "xhigh", "max"];

export const AGENT_SECTIONS: Section[] = [
  {
    id: "claude",
    title: "Claude",
    icon: "bi-robot",
    scope: "project",
    blurb: "Model and effort for the Claude adapter. Default: Ralphy's built-in choice.",
    items: [
      {
        key: "claude.plan_model",
        label: "Planning model",
        type: "select",
        options: ["opus", "sonnet"],
        default: "opus",
        help: "Which model writes the plan.",
      },
      {
        key: "claude.plan_effort",
        label: "Planning effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help: "Reasoning effort for the planner.",
      },
      {
        key: "claude.default_exec_model",
        label: "Default execution model",
        type: "select",
        options: ["sonnet", "opus"],
        default: "sonnet",
        help: "Model that executes the plan, unless the plan names one.",
      },
      {
        key: "claude.exec_effort",
        label: "Execution effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help: "Reasoning effort for the executor.",
      },
      {
        key: "claude.max_minutes_per_issue",
        label: "Minutes per issue",
        type: "number",
        default: 0,
        min: 0,
        help: "Time limit per issue, in minutes, for every agent. Use 0 for no limit.",
      },
      {
        key: "claude.console_name",
        label: "Give Claude the console name",
        type: "toggle",
        default: false,
        help:
          "Start Claude with the console name as its session name, such as wb-fincal-1. Other " +
          "Claude sessions use that name to send it messages. When off, Claude picks the name.",
      },
      {
        key: "claude.console_classic_screen",
        label: "Keep Claude's text in the console",
        type: "toggle",
        default: false,
        help:
          "Start Claude in its classic view. The conversation stays in the console's text, with " +
          "a scrollbar. When off, Claude follows its own settings; its full-screen view scrolls " +
          "by itself and shows no scrollbar. Applies to consoles opened after the change.",
      },
      {
        key: "claude.console_context_limit",
        label: "Context limit in consoles (tokens)",
        type: "number",
        default: "",
        min: 100_000,
        max: 1_000_000,
        help:
          "Claude makes a long conversation shorter before this size. A smaller limit costs " +
          "less, but Claude forgets more. Try 250000. Empty: Claude chooses. For new consoles.",
      },
      {
        key: "claude.console_subagent_model",
        label: "Subagent model in consoles",
        type: "select",
        options: ["haiku", "sonnet", "opus", "fable"],
        default: "",
        help: "The model of a subagent, unless Claude asks for another one.",
      },
      {
        key: "claude.console_subagent_model_force",
        label: "Always use this subagent model",
        type: "toggle",
        default: false,
        needs: "claude.console_subagent_model",
        help:
          "Claude cannot choose a stronger model for a difficult task, such as a review. " +
          "Needs a subagent model above.",
      },
      {
        key: "claude.run_without_guard_proof_i_understand_the_risk",
        label: "Run without the hook check",
        type: "toggle",
        default: false,
        // Shown, never edited here: on, a session goes on when its guard may
        // not run, so the daemon denies the key at the remote boundary
        // (dispatch.rs LOCAL_ONLY_KEYS) and would refuse the save.
        readonly: true,
        help:
          "Let a Claude session start even when its hooks cannot be checked. The guard may then " +
          "not run. Each such session writes a warning to the run. Read-only here. Change it in " +
          "a terminal: ralphy config set claude.run_without_guard_proof_i_understand_the_risk " +
          "true",
      },
    ],
  },
  {
    id: "copilot",
    title: "Copilot",
    icon: "bi-robot",
    scope: "project",
    blurb: "Model and effort for the Copilot adapter.",
    items: [
      {
        key: "copilot.plan_model",
        label: "Planning model",
        type: "text",
        placeholder: "Leave empty for the default",
        default: "",
        help: "The model that writes the plan, by the name that Copilot has for it.",
      },
      {
        key: "copilot.plan_effort",
        label: "Planning effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help: "Reasoning effort for the planner. Not set: the effort of Claude.",
      },
      {
        key: "copilot.exec_model",
        label: "Execution model",
        type: "text",
        placeholder: "Leave empty for the default",
        default: "",
        help: "The model that executes the plan.",
      },
      {
        key: "copilot.exec_effort",
        label: "Execution effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help: "Reasoning effort for the executor. Not set: the effort of Claude.",
      },
    ],
  },
  {
    id: "antigravity",
    title: "Antigravity",
    icon: "bi-robot",
    scope: "project",
    blurb: "Model and effort for the Antigravity adapter.",
    items: [
      {
        key: "antigravity.plan_model",
        label: "Planning model",
        type: "text",
        placeholder: "Leave empty for the default",
        default: "",
        help:
          "The model that writes the plan. To see the names, run in a terminal: " +
          "ralphy models --agent antigravity",
      },
      {
        key: "antigravity.plan_effort",
        label: "Planning effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help:
          "Used only with a model above whose name has no effort in it. " +
          "Not set: the effort of Claude.",
      },
      {
        key: "antigravity.exec_model",
        label: "Execution model",
        type: "text",
        placeholder: "Leave empty for the default",
        default: "",
        help: "The model that executes the plan.",
      },
      {
        key: "antigravity.exec_effort",
        label: "Execution effort",
        type: "select",
        options: EFFORTS,
        default: "",
        help:
          "Used only with a model above whose name has no effort in it. " +
          "Not set: the effort of Claude.",
      },
      {
        key: "antigravity.console_agent_workflow_i_understand_the_risk",
        label: "Let the agent push in consoles",
        type: "toggle",
        default: false,
        help:
          "The agent of an Antigravity console may switch branches, push and write pull " +
          "requests. A run still cannot. Applies to consoles opened after the change.",
      },
    ],
  },
  {
    id: "grok",
    title: "Grok Build",
    icon: "bi-slash-circle",
    scope: "project",
    blurb: "Settings for the Grok Build adapter.",
    items: [
      {
        key: "grok.allow_paid_usage",
        label: "Allow paid use after the plan ends",
        type: "toggle",
        default: false,
        help:
          "A run goes on when your plan is used up, and the vendor charges your account. " +
          "When off, the run stops at 100% of the plan.",
      },
    ],
  },
  {
    id: "opencode",
    title: "OpenCode",
    icon: "bi-terminal",
    scope: "project",
    blurb: "Settings for the OpenCode adapter.",
    items: [
      {
        key: "opencode.model",
        label: "Model",
        type: "text",
        placeholder: "Leave empty to let OpenCode choose",
        default: "",
        help: "The OpenCode model to use. Leave empty for the OpenCode default.",
      },
    ],
  },
];
