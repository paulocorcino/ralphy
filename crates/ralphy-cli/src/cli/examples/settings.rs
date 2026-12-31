//! The examples of the commands for the settings, the vault, Telegram and usage.

use super::CommandExamples;

pub(super) const EXAMPLES: &[CommandExamples] = &[
    (
        "config set",
        &[
            (
                "Make each new run branch start from develop",
                "ralphy config set base_branch develop",
            ),
            (
                "Set the command that checks the work on an issue when its plan has no checks",
                "ralphy config set verify.command \"cargo test\"",
            ),
            (
                "Copy the ignored files .env and .vscode into each new worktree",
                "ralphy config set worktree.copy \".env,.vscode/\"",
            ),
        ],
    ),
    (
        "config unset",
        &[(
            "Remove the setting base_branch, so the default applies",
            "ralphy config unset base_branch",
        )],
    ),
    (
        "config get",
        &[
            ("Show every setting of this repo", "ralphy config get"),
            (
                "Read every setting as JSON; a setting that is not set is null",
                "ralphy config get --json",
            ),
        ],
    ),
    (
        "vault list",
        &[
            (
                "See the secrets and the variable names of the vault; no value is shown",
                "ralphy vault list",
            ),
            (
                "See the vault of another registered project",
                "ralphy vault list --in ../api",
            ),
        ],
    ),
    (
        "vault show",
        &[(
            "Show the fields of the secret github; a hidden value is not shown",
            "ralphy vault show github",
        )],
    ),
    (
        "vault run",
        &[
            (
                "Run the tests with the secrets of the profile dev; the values are not shown",
                "ralphy vault run -- npm test",
            ),
            (
                "See the variables the profile prod would give, and run nothing",
                "ralphy vault run --dry-run --profile prod",
            ),
            (
                "Run a script with the secrets of the profile prod",
                "ralphy vault run --profile prod -- python deploy.py",
            ),
        ],
    ),
    (
        "vault shell",
        &[(
            "Start your shell with the secrets of the profile dev, in your own terminal",
            "ralphy vault shell",
        )],
    ),
    (
        "vault set",
        &[
            (
                "Save the variable TOKEN in the field token of the secret github (POSIX shell)",
                "printf %s \"$TOKEN\" | ralphy vault set github token",
            ),
            (
                "Save the variable TOKEN in the field token of the secret github (PowerShell 7)",
                "$env:TOKEN | ralphy vault set github token",
            ),
        ],
    ),
    (
        "vault add",
        &[(
            "Keep the file .env of this checkout in the vault",
            "ralphy vault add .env",
        )],
    ),
    (
        "usage",
        &[
            (
                "Show the tokens the agents used in this project, and their cost",
                "ralphy usage",
            ),
            (
                "Show the usage by model since a date",
                "ralphy usage --by model --since 2026-12-01",
            ),
            (
                "Export the usage of another project as JSON",
                "ralphy usage --project octo/app --format json",
            ),
        ],
    ),
    (
        "models",
        &[
            ("List the models OpenCode can use", "ralphy models"),
            (
                "List the models Antigravity can use",
                "ralphy models --agent antigravity",
            ),
        ],
    ),
    (
        "telegram setup",
        &[(
            "Save the bot token of RALPHY_TELEGRAM_TOKEN, then send /start to the bot",
            "ralphy telegram setup",
        )],
    ),
    (
        "telegram test",
        &[(
            "Send a test message, to check the token and the chat",
            "ralphy telegram test",
        )],
    ),
    (
        "telegram status",
        &[(
            "Show the chat and part of the token",
            "ralphy telegram status",
        )],
    ),
    (
        "telegram disable",
        &[(
            "Stop the Telegram messages and remove their settings",
            "ralphy telegram disable",
        )],
    ),
];
