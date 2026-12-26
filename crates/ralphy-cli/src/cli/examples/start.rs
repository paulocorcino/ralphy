//! The examples of the commands that set up, check, update and remove Ralphy.

use super::CommandExamples;

pub(super) const EXAMPLES: &[CommandExamples] = &[
    (
        "guide",
        &[(
            "Learn the safe commands and the common tasks",
            "ralphy guide",
        )],
    ),
    (
        "install",
        &[
            (
                "Make ralphy a command of every folder, in the default folder",
                "ralphy install",
            ),
            (
                "Replace the installed ralphy with a copy of this program",
                "ralphy install --copy --force",
            ),
        ],
    ),
    (
        "doctor",
        &[
            (
                "Check the tools, the secrets of the daemon, and the hosts with an old SSH key",
                "ralphy doctor",
            ),
            (
                "Read the result as JSON, for a program",
                "ralphy doctor --json",
            ),
        ],
    ),
    (
        "uninstall",
        &[
            (
                "Remove ralphy and the start of the daemon at login; keep its folder",
                "ralphy uninstall",
            ),
            (
                "Also delete the folder of Ralphy, after a question",
                "ralphy uninstall --purge",
            ),
        ],
    ),
    (
        "init",
        &[
            ("Set up the repo of this folder", "ralphy init"),
            (
                "Set up a repo with Codex as the agent that writes the first issues",
                "ralphy init --repo ../my-app --agent codex",
            ),
        ],
    ),
    (
        "open",
        &[("Open the tray icon and the ADE in a window", "ralphy open")],
    ),
    (
        "update",
        &[
            (
                "See if a newer release is published, and change nothing",
                "ralphy update --check",
            ),
            ("Update to the newest release candidate", "ralphy update"),
            (
                "Update to the newest stable release",
                "ralphy update --channel stable",
            ),
        ],
    ),
];
