//! The examples of the commands that read and work the issue queue, and of worktrees.

use super::CommandExamples;

pub(super) const EXAMPLES: &[CommandExamples] = &[
    (
        "issues",
        &[
            (
                "List the issue queue as a run would work it",
                "ralphy issues",
            ),
            (
                "Read the issue queue as JSON, only the fields you need",
                "ralphy issues --format json --fields number,queue_status",
            ),
            (
                "Read issue 42 in detail, with its body and comments, as JSON",
                "ralphy issues show 42 --format json",
            ),
        ],
    ),
    (
        "triage",
        &[
            (
                "Sort the issues labeled triage-agent; see a preview before any change",
                "ralphy triage",
            ),
            (
                "Sort them with Codex and apply the results without a question",
                "ralphy triage --agent codex --yes",
            ),
        ],
    ),
    (
        "run",
        &[
            ("Work the whole issue queue with Claude", "ralphy run"),
            (
                "Work only issue 42: Claude plans and OpenCode does the work",
                "ralphy run --only-issue 42 --agent opencode --plan-agent claude",
            ),
            (
                "Write the plans of the queue and change no files",
                "ralphy run --dry-run",
            ),
        ],
    ),
    (
        "stop",
        &[
            ("Ask the run in this repo to stop", "ralphy stop"),
            (
                "Ask the run to stop and read the answer as JSON",
                "ralphy stop --format json",
            ),
        ],
    ),
    (
        "worktree list",
        &[
            ("List the worktrees of this repo", "ralphy worktree list"),
            (
                "Read the worktrees as JSON, for a program",
                "ralphy worktree list --format json",
            ),
        ],
    ),
    (
        "worktree add",
        &[
            (
                "Make the worktree fix-login on a new branch fix-login, from the current branch",
                "ralphy worktree add fix-login",
            ),
            (
                "Make the worktree fix-login on a new branch that starts from main",
                "ralphy worktree add fix-login --base main",
            ),
        ],
    ),
    (
        "worktree remove",
        &[(
            "Remove the worktree fix-login and its branch, after the branch is merged",
            "ralphy worktree remove fix-login",
        )],
    ),
    (
        "worktree gc",
        &[
            (
                "See which finished worktrees of agents would go, and change nothing",
                "ralphy worktree gc --dry-run",
            ),
            (
                "Remove the worktrees that agents made and left finished",
                "ralphy worktree gc",
            ),
        ],
    ),
    (
        "consolidate",
        &[
            (
                "Merge the notes of the runs into KNOWLEDGE.md",
                "ralphy consolidate",
            ),
            (
                "Merge them with Codex, and stop it after 10 minutes",
                "ralphy consolidate --agent codex --max-minutes 10",
            ),
        ],
    ),
    (
        "schedule install",
        &[
            (
                "Start a run every 30 minutes, when no run is working",
                "ralphy schedule install run",
            ),
            (
                "Sort the triage issues and then start a run, every hour",
                "ralphy schedule install run --every 1h --with-triage",
            ),
            (
                "Sort the triage issues every 2 hours",
                "ralphy schedule install triage --every 2h",
            ),
        ],
    ),
    (
        "schedule status",
        &[(
            "Show the timers of this repo and when they ran",
            "ralphy schedule status",
        )],
    ),
    (
        "schedule remove",
        &[
            ("Remove the timer of the run", "ralphy schedule remove run"),
            (
                "Remove every timer of this repo",
                "ralphy schedule remove --all",
            ),
        ],
    ),
];
