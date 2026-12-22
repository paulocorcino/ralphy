//! The examples of the commands for the settings, the vault, Telegram and usage.

use super::CommandExamples;

pub(super) const EXAMPLES: &[CommandExamples] = &[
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
                "Save the variable TOKEN in the field token of the secret github (PowerShell)",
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
];
