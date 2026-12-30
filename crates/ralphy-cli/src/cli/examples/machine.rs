//! The examples of the commands for the daemon, the tray, hosts and consoles.

use super::CommandExamples;

pub(super) const EXAMPLES: &[CommandExamples] = &[
    (
        "daemon",
        &[
            (
                "Start the daemon in this terminal, on its stored port",
                "ralphy daemon",
            ),
            (
                "Start the daemon on the port 7300",
                "ralphy daemon --port 7300",
            ),
        ],
    ),
    (
        "daemon setup",
        &[
            (
                "Name the daemon and choose its avatar, with questions",
                "ralphy daemon setup",
            ),
            (
                "Set the name and the avatar with no question",
                "ralphy daemon setup --name office-pc --avatar 3",
            ),
        ],
    ),
    (
        "daemon status",
        &[(
            "Show the name of the daemon and the address to open",
            "ralphy daemon status",
        )],
    ),
    (
        "daemon add",
        &[
            (
                "Add the repo of this folder to the daemon",
                "ralphy daemon add .",
            ),
            (
                "Make a new folder with a git repo in it, and add it",
                "ralphy daemon add ../new-app --init --create",
            ),
        ],
    ),
    (
        "daemon remove",
        &[(
            "Remove the repo octo/app from the daemon",
            "ralphy daemon remove octo/app",
        )],
    ),
    (
        "daemon install",
        &[
            (
                "Start the daemon and the tray when you log in",
                "ralphy daemon install",
            ),
            (
                "Start only the daemon when you log in",
                "ralphy daemon install --no-tray",
            ),
            (
                "Reach the daemon by a domain, through a proxy on this computer that serves https",
                "ralphy daemon install --allowed-host ralphy.example.com",
            ),
        ],
    ),
    (
        "daemon uninstall",
        &[(
            "Stop starting the daemon when you log in",
            "ralphy daemon uninstall",
        )],
    ),
    (
        "daemon restart",
        &[(
            "Restart the daemon after an update; it asks first when consoles are open",
            "ralphy daemon restart",
        )],
    ),
    (
        "daemon stop",
        &[(
            "Stop the daemon; it asks first when consoles are open",
            "ralphy daemon stop",
        )],
    ),
    (
        "daemon require-token",
        &[(
            "Ask for the access token on every request, also from this computer",
            "ralphy daemon require-token on",
        )],
    ),
    (
        "daemon hide-from-neighbors",
        &[(
            "Hide this daemon from the other accounts of this computer",
            "ralphy daemon hide-from-neighbors on",
        )],
    ),
    (
        "daemon rotate-token",
        &[(
            "Change the access token; the other computers must get the new one",
            "ralphy daemon rotate-token",
        )],
    ),
    (
        "tray",
        &[(
            "Show the tray icon, which starts the daemon and opens the ADE",
            "ralphy tray",
        )],
    ),
    (
        "tray install",
        &[
            (
                "Add Ralphy to the menu of applications, as you chose before about the login",
                "ralphy tray install",
            ),
            (
                "Add Ralphy to the menu, but do not start it when you log in",
                "ralphy tray install --no-login",
            ),
        ],
    ),
    (
        "tray uninstall",
        &[(
            "Remove the menu entry and the login entry of the tray",
            "ralphy tray uninstall",
        )],
    ),
    (
        "host add",
        &[
            (
                "Add the computer of the SSH alias build-box as a peer",
                "ralphy host add build-box",
            ),
            (
                "Add a computer by its user and address, and name its daemon lab",
                "ralphy host add ana@192.168.1.20 --name lab",
            ),
        ],
    ),
    (
        "host check",
        &[(
            "See what the computer build-box needs before you add it",
            "ralphy host check build-box",
        )],
    ),
    (
        "host install",
        &[(
            "Install the version of Ralphy of this computer on build-box",
            "ralphy host install build-box",
        )],
    ),
    (
        "host update",
        &[(
            "Update the host build-box to the version of Ralphy of this computer",
            "ralphy host update build-box",
        )],
    ),
    (
        "host remove",
        &[
            (
                "Remove the host lab and forget it here",
                "ralphy host remove lab",
            ),
            (
                "Remove the host lab and change its access token",
                "ralphy host remove lab --rotate-token",
            ),
            (
                "Do the same, and close the consoles open on lab without a question",
                "ralphy host remove lab --rotate-token --yes",
            ),
            (
                "Remove the host lab and uninstall Ralphy from it",
                "ralphy host remove lab --uninstall",
            ),
        ],
    ),
    (
        "host aliases",
        &[(
            "List the hosts of your SSH config as JSON",
            "ralphy host aliases",
        )],
    ),
    (
        "host key",
        &[(
            "See if this computer knows the host key of build-box, as JSON",
            "ralphy host key build-box",
        )],
    ),
    (
        "host trust",
        &[(
            "Trust the host key of build-box, after you checked its fingerprint",
            concat!(
                "ralphy host trust build-box --fingerprint ",
                "SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8",
            ),
        )],
    ),
    (
        "console list",
        &[
            ("List the consoles of the daemon", "ralphy console list"),
            (
                "Read the consoles as JSON, for a program",
                "ralphy console list --format json",
            ),
        ],
    ),
    (
        "console show",
        &[("Show the console named api-1", "ralphy console show api-1")],
    ),
    (
        "console processes",
        &[(
            "List the processes of the console api-1 as JSON",
            "ralphy console processes api-1 --format json",
        )],
    ),
    (
        "console deactivate",
        &[(
            "End the processes of the console api-1 and keep its conversation",
            "ralphy console deactivate api-1",
        )],
    ),
    (
        "console continue",
        &[(
            "Start the inactive console api-1 again, on the same conversation",
            "ralphy console continue api-1",
        )],
    ),
    (
        "console new",
        &[(
            "Start a new conversation in the console api-1, with no question",
            "ralphy console new api-1 --yes",
        )],
    ),
    (
        "console survey on",
        &[(
            "Record the processes and memory of each console, once a minute",
            "ralphy console survey on",
        )],
    ),
    (
        "console survey off",
        &[(
            "Stop the record of the consoles",
            "ralphy console survey off",
        )],
    ),
    (
        "console survey status",
        &[(
            "See if the survey records now",
            "ralphy console survey status",
        )],
    ),
    (
        "console survey summary",
        &[(
            "Sum up what the survey recorded in the last 3 days",
            "ralphy console survey summary --days 3",
        )],
    ),
    (
        "console auto-sleep on",
        &[(
            "Put each agent console to sleep after it is idle for 90 minutes",
            "ralphy console auto-sleep on --after 90",
        )],
    ),
    (
        "console auto-sleep off",
        &[(
            "Keep the idle agent consoles awake",
            "ralphy console auto-sleep off",
        )],
    ),
    (
        "console auto-sleep status",
        &[(
            "See if idle agent consoles go to sleep, and after what time",
            "ralphy console auto-sleep status",
        )],
    ),
];
