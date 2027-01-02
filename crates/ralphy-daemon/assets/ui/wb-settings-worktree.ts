// The git sections of the settings schema (`WB_SETTINGS` in wb-settings.ts): how a run
// uses branches, and what a worktree gets.
import type { Section } from "./wb-settings.ts";

export const GIT_SECTIONS: Section[] = [
  {
    id: "branch",
    title: "Branch & Git",
    icon: "bi-git",
    scope: "project",
    blurb: "Where each run commits. Both modes need a clean working tree.",
    items: [
      {
        key: "base_branch",
        label: "Base branch",
        type: "text",
        placeholder: "origin/main",
        default: "origin/main",
        help: "Branch or commit a new run branch starts from (‘new branch’ mode only).",
      },
      {
        key: "branch_mode",
        label: "Branch mode",
        type: "select",
        options: ["new", "current"],
        default: "new",
        help:
          "With “new”, each run creates an afk/run-… branch. With “current”, runs commit on the " +
          "current branch.",
      },
      {
        key: "runs.agent_push_i_understand_the_risk",
        label: "Let the agent push in runs",
        type: "toggle",
        default: false,
        help:
          "The agent of a run may push with git when the issue asks for it. The push can come " +
          "before the work is checked. When off, Ralphy blocks it. Applies to runs started after " +
          "the change.",
      },
    ],
  },
  {
    id: "worktrees",
    title: "Worktrees",
    icon: "bi-diagram-2",
    scope: "project",
    blurb: "Separate copies of the project folder, so agents do not change the same files.",
    items: [
      {
        key: "worktree.allow_outside",
        label: "Allow agent worktrees outside the project",
        type: "toggle",
        default: false,
        help:
          "When on, an agent may make a worktree outside the project folder, and a run does not " +
          "fail for it. A worktree a console makes outside the project shows on the attention " +
          "list.",
      },
      {
        key: "worktree.copy",
        label: "Copy into new worktrees",
        type: "lines",
        placeholder: ".env",
        default: "",
        help:
          "Files and folders that git ignores, one on each line. Ralphy copies them into each " +
          "worktree it makes.",
      },
      {
        key: "worktree.share",
        label: "Share with new worktrees",
        type: "lines",
        placeholder: "node_modules",
        default: "",
        help:
          "Folders that git ignores, one on each line. They are linked, not copied: a change in " +
          "a worktree also changes the project folder.",
      },
    ],
  },
];
