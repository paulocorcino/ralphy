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
];
