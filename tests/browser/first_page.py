"""What a check does before its first click: the daemon has a name, no bar covers
the page, and the plain consoles run.

A script in an area folder imports it like this:
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    import first_page
"""

import subprocess

# The person's own daemon makes this bar show, and it covers title buttons.
REMOVE_NEIGHBOR_BAR = "() => document.querySelector('.neighbor-bar')?.remove()"
STOPPED = "This console is not running."


def name_daemon(exe, env):
    """A daemon with no name shows the first-run setup page over the ADE."""
    subprocess.run(
        [str(exe), "daemon", "setup", "--name", "local", "--avatar", "1"],
        env=env,
        check=True,
        capture_output=True,
    )


def hide_neighbor_bar(page):
    """Keep the bar away on this page and after a reload. Call it before `goto`."""
    page.add_init_script(f"document.addEventListener('DOMContentLoaded', {REMOVE_NEIGHBOR_BAR});")


def start_consoles(page):
    """Click Start on each plain console that does not run, and wait for them: the
    page starts none when it loads. An agent console stays as it is, because its
    button starts a real vendor CLI. The maximized console, which is on top, takes
    the focus: a console with the focus does not sleep."""
    started = page.evaluate(
        """(text) => { const notes = [...document.querySelectorAll('.session-window.placeholder .session-offline')]
          .filter((n) => n.textContent.includes(text));
        for (const n of notes) n.querySelector('.session-reconnect').click();
        return notes.length; }""",
        STOPPED,
    )
    if not started:
        return
    page.wait_for_function(
        """(text) => ![...document.querySelectorAll('.session-offline')].some((n) => n.textContent.includes(text))
          && [...document.querySelectorAll('.session-window:not(.placeholder)')]
            .every((w) => w._term?.sessionId != null && w._term.term.cols > 0)""",
        arg=STOPPED,
        timeout=30000,
    )
    page.evaluate(
        "() => document.querySelector('.session-window.maximized')"
        "?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))"
    )
    page.wait_for_timeout(600)
