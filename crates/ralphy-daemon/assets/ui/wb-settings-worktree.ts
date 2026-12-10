// The git sections of the settings schema (`WB_SETTINGS` in wb-settings.ts): how a run
// uses branches, and where an agent may make a worktree.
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
    ],
  },
  {
    id: "worktrees",
    title: "Agent worktrees",
    icon: "bi-diagram-2",
    scope: "project",
    blurb: "Working trees that an agent makes by itself, beside the worktrees Ralphy makes.",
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
    ],
  },
];
