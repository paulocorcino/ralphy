/* ---------------------------------------------------------------------------
   ralphy workbench shell — the settings schema

   WB_SETTINGS — a data-driven description of ralphy's real configuration
      surface (mirrors the persisted `ralphy config` keys plus the events and
      telegram stores). The Settings modal renders itself
      from this array, so adding a knob is a data edit, not markup. Every item
      carries a plain-English `help` line — the panel is meant to read easily.

      A `scope: "project"` item is an INTENT ON THE CLI: the panel saves it with
      `config.set`, which the daemon relays to `ralphy config set`, which
      refuses any key outside its `SUPPORTED_KEYS`. So an item here that names
      no persisted key is a control that renders, accepts a click, and comes
      back refused — which is what the Schedule section and an "Eligible labels"
      field did until they were removed. `readonly: true` is the declaration for
      the one remaining case: a key the panel can READ but the daemon refuses to
      write. A Rust gate holds both halves —
      `every_settable_key_the_panel_offers_is_a_key_the_cli_accepts`.

      A `default` is the value Ralphy uses when nothing is set, and each
      value a control sends must be one the CLI stores:
      `ui-tests/fixtures/settings/contract.json` holds both, a page test
      compares it with this schema, and `config/contract_tests.rs` with the CLI.

      Sources in the real tree (for anyone wiring this to a backend):
        • persisted keys ...... crates/ralphy-cli/src/config.rs  (SUPPORTED_KEYS)
        • queue/branch/verify . crates/ralphy-core/src/settings.rs
        • claude.* ............ crates/ralphy-agent-claude/src/settings.rs
        • opencode.model ...... crates/ralphy-agent-opencode/src/lib.rs
        • copilot.*, antigravity.*  src/settings.rs of the crate of each agent
        • events.* ............ crates/ralphy-cli/src/events/config.rs
        • telegram ............ crates/ralphy-cli/src/telegram/config.rs

   NB: in daemon mode, changes persist and authenticate for real via the
   daemon's `config.set`/`config.unset` and auth verbs; this module only
   describes the shape of the settings and emits intents on the
   workbench:action seam.
--------------------------------------------------------------------------- */

import { AGENT_SECTIONS } from "./wb-settings-agents.ts";
import { GIT_SECTIONS } from "./wb-settings-worktree.ts";

// `scope` groups the nav: "daemon" settings belong to this machine's background
// service (shared across every project); "project" settings are persisted per
// repo in <repo>/.ralphy/settings.json, so they follow whichever project is
// open; "client" settings are this BROWSER profile's own, held in the view
// store (wb-client-view.ts) and never sent to the daemon.
/** The three stores a setting can live in; see the paragraph above. */
export type Scope = "daemon" | "project" | "client";
/**
 * One control of a section. `select` is a list of choices, `lines` a list of names with one on
 * each line, `toggle` a check box, and `secret` a value the page never receives: it says only
 * whether one is set.
 */
export type Item = {
  key: string;
  label: string;
  type: "text" | "number" | "select" | "lines" | "toggle" | "secret";
  help: string;
  // The value in use when nothing is set; "" when Ralphy has none.
  default: string | number | boolean;
  placeholder?: string;
  options?: readonly string[];
  // A read-only item is disabled, not editable: the daemon refuses to write its key, the value
  // stays readable.
  readonly?: boolean;
  // The key of a list that must have a choice before this one can be turned on.
  needs?: string;
  min?: number;
  max?: number;
};
/** One nav section of the Settings dialog. */
export type Section = {
  id: string;
  title: string;
  icon: string;
  scope: Scope;
  blurb: string;
  items: Item[];
};

export const WB_SETTINGS: Section[] = [
  {
    id: "consoles",
    title: "Consoles",
    icon: "bi-window-stack",
    scope: "client",
    blurb:
      "How consoles look, and how they are restored when this page opens. Saved in this browser " +
      "only.",
    items: [
      {
        key: "consoles.font_size",
        label: "Console text size",
        type: "number",
        default: 15,
        min: 10,
        max: 28,
        help:
          "The size of the text in every console, in pixels. Smaller text puts more characters " +
          "in each column.",
      },
      {
        key: "consoles.key_bar",
        label: "Console key bar",
        type: "select",
        options: ["on", "off"],
        default: "",
        help:
          "Shows Esc, Tab, Shift, Ctrl, Enter, the arrows and ^C under each console. By default, " +
          "only on touch screens.",
      },
    ],
  },
  {
    id: "notifications",
    title: "Notifications",
    icon: "bi-bell",
    scope: "client",
    blurb: "Notifications for the requests that wait for you. Saved in this browser only.",
    items: [
      {
        key: "notifications.browser",
        label: "Notify me in this browser",
        type: "toggle",
        default: false,
        help:
          "Shows a notification when a new request waits for you and this tab is hidden. " +
          "The browser asks for permission the first time.",
      },
    ],
  },
  // No items: the section has its own body (wb-quota-setting.ts).
  {
    id: "daemon",
    title: "Daemon",
    icon: "bi-hdd-network",
    scope: "daemon",
    blurb:
      "The background service that hosts this UI. Shared by every project. Set the password and " +
      "two-factor in the account menu, under “Security settings”.",
    items: [],
  },
  // No items: the section has its own body (wb-automatic-sleep.ts).
  {
    id: "automatic-sleep",
    title: "Sleep and start",
    icon: "bi-moon",
    scope: "daemon",
    blurb: "An idle agent goes to sleep and frees memory. A click starts it again.",
    items: [],
  },
  // No items: the section has its own body (wb-containers-setting.ts).
  {
    id: "containers",
    title: "Containers",
    icon: "bi-box",
    scope: "daemon",
    blurb: "The list of the containers on the computer of this daemon.",
    items: [],
  },
  {
    id: "events",
    title: "Events sink",
    icon: "bi-broadcast",
    scope: "project",
    blurb: "Send run activity as CloudEvents to an external endpoint.",
    items: [
      {
        key: "events.url",
        label: "Endpoint URL",
        type: "text",
        placeholder: "https://…",
        default: "",
        help: "The address that receives the events. Leave empty to turn events off.",
      },
      {
        key: "events.token",
        label: "Bearer token",
        type: "secret",
        default: "",
        // Shown as set/unset, never edited here: the bearer every event carries
        // to the sink is a credential a browser session must not be able to
        // redirect, so the daemon denies the key at the remote boundary
        // (dispatch.rs LOCAL_ONLY_KEYS) and would refuse the save.
        readonly: true,
        help:
          "Sent as ‘Authorization: Bearer …’ with every event, only to the server of the address " +
          "above. Read-only here.",
      },
    ],
  },
  // No items: the section has its own body (wb-telegram-setup.ts). The page
  // sends the bot token once and never reads it back.
  {
    id: "telegram",
    title: "Telegram",
    icon: "bi-send",
    scope: "daemon",
    blurb:
      "A message to your Telegram chat when an agent waits for you and you are away. " +
      "This daemon sends the messages of its peers too, so set the bot up here only.",
    items: [],
  },
  // No items: the section has its own body (wb-cloud-storage.ts).
  {
    id: "cloud-storage",
    title: "Cloud storage",
    icon: "bi-cloud",
    scope: "daemon",
    blurb:
      "Ralphy keeps a cloud copy of each project vault in your Google Drive. " +
      "You can restore it on another machine.",
    items: [],
  },
  // No items: the section has its own body in index.html, and the list it
  // shows is read from the daemon (wb-desk-history.ts).
  {
    id: "desk-history",
    title: "Desk history",
    icon: "bi-clock-history",
    scope: "daemon",
    blurb:
      "The last 50 layouts of your consoles, fences and notes. Restore one, or save it as a file.",
    items: [],
  },
  // No items: the section has its own body in index.html, an Alpine
  // component that reads the audit log (wb-devices.ts).
  {
    id: "devices",
    title: "Devices",
    icon: "bi-phone",
    scope: "daemon",
    blurb: "The browsers that connected to this daemon, from where, and what each one changed.",
    items: [],
  },
  {
    id: "queue",
    title: "Queue",
    icon: "bi-list-check",
    scope: "project",
    blurb: "Which issues a run works on, what it reads, and when it stops an agent.",
    items: [
      {
        key: "queue.assignee",
        label: "Assignee filter",
        type: "text",
        placeholder: "GitHub login or @me",
        default: "",
        help:
          "Only pick issues assigned to this GitHub login. Leave empty for any issue. Use @me " +
          "for yourself.",
      },
      {
        key: "queue.trust_all_comments",
        label: "Read every issue comment",
        type: "toggle",
        default: false,
        // Shown, never edited here: on, a stranger's comment reaches the
        // agent's prompt, so the daemon denies the key at the remote boundary
        // (dispatch.rs LOCAL_ONLY_KEYS) and would refuse the save.
        readonly: true,
        help:
          "Send comments from any GitHub account to the agent. When off, only comments from " +
          "owners, members and collaborators are read. When on, anyone can add text to the " +
          "prompt of a labelled issue on a public repository. Read-only here. Change it in a " +
          "terminal: ralphy config set queue.trust_all_comments true",
      },
      {
        key: "idle_minutes",
        label: "Minutes with no progress",
        type: "number",
        default: "",
        min: 0,
        help:
          "A run stops an agent that shows no progress for this long. Empty: 20 minutes, or 45 " +
          "for Claude in a terminal session. Use 0 to turn this off.",
      },
    ],
  },
  ...GIT_SECTIONS,
  {
    id: "files",
    title: "Files",
    icon: "bi-file-earmark-text",
    scope: "project",
    blurb: "How the ADE reads this project's text files.",
    items: [
      {
        key: "files.encoding",
        label: "Fallback encoding",
        type: "select",
        // WHATWG labels the daemon's decoder names (ADR-0036 amendment
        // 2026-09-22). UTF-8 and UTF-16 are recognised before this applies, so
        // they are not choices here.
        options: [
          "windows-1252",
          "iso-8859-2",
          "iso-8859-15",
          "windows-1250",
          "windows-1251",
          "koi8-r",
          "shift_jis",
          "euc-jp",
          "gbk",
          "big5",
          "euc-kr",
        ],
        default: "windows-1252",
        help:
          "How a file that is not UTF-8 or UTF-16 is read and saved. A file's tab can still " +
          "reopen it with another encoding.",
      },
    ],
  },
  {
    id: "verify",
    title: "Verify gate",
    icon: "bi-shield-check",
    scope: "project",
    blurb: "The check Ralphy runs before closing an issue.",
    items: [
      {
        key: "verify.command",
        label: "Fallback verify command",
        type: "text",
        placeholder: "For example, cargo test",
        default: "",
        // Shown, never edited here: the value becomes argv[0] of a child a
        // LATER run spawns, so the daemon denies it at the remote boundary
        // (dispatch.rs LOCAL_ONLY_KEYS) and would refuse the save. Reading it
        // is the point — a gate you cannot see is worse than one you cannot
        // edit from a browser.
        readonly: true,
        help:
          "Runs before an issue is closed, when the plan has no ‘## Verify’ section. Read-only " +
          "here. Set it in a terminal: ralphy config set verify.command '…'",
      },
      {
        key: "verify.require_verify_gate",
        label: "Require a verify gate",
        type: "toggle",
        default: false,
        help: "When on, an issue with no verify gate is held for review instead of closed.",
      },
    ],
  },
  ...AGENT_SECTIONS,
  {
    id: "remote",
    title: "Remote control",
    icon: "bi-phone",
    scope: "project",
    blurb: "Follow and join runs from Claude's mobile app.",
    items: [
      {
        key: "remote_control",
        label: "Enable remote control",
        type: "toggle",
        default: false,
        help: "Let “Remote Control” in the Claude mobile app follow and join a run. Claude only.",
      },
    ],
  },
];
