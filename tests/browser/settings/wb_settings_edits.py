"""Settings keeps an edit the operator makes while a save runs, and ends with what is stored.

A real daemon runs over a scratch `RALPHY_DAEMON_DIR` with one scratch project,
and the real page runs in the browser, with its real Alpine bindings. The script
answers the `config.*` commands itself (`page.route`), so it chooses when a reply
comes and which one is lost. Nothing else is replaced.

It checks: text typed during a save stays and is saved next; two quick clicks go
one at a time, in order; a change that was stored before a lost answer shows as
stored; a stored model the list does not have comes back after a refusal; a
number the browser cannot read is not sent; a failed read offers Try again;
closing the project clears its values; each control has its label.

The daemon is stopped through its own handle, never by name.
Run: python tests/browser/settings/wb_settings_edits.py [chromium|firefox|webkit]
(exit 0 = all pass)
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE.parent / "setup"))
import first_page  # noqa: E402
from playwright.sync_api import sync_playwright  # noqa: E402
from wb_setup_step1 import (  # noqa: E402
    EXE,
    SHOTS,
    build,
    check,
    free_port,
    results,
    scratch_env,
    start_daemon,
    stop,
    wait_listening,
)

BRANCH = "#set-base_branch"
NAME = "#set-claude-console_name"
LIMIT = "#set-claude-console_context_limit"
MODEL = "#set-claude-plan_model"
OK = {"status": "ok"}
OFFLINE = None
UNREADABLE = {"chromium": "25e", "firefox": "250k", "webkit": "25e"}
CHECKS = 18


class Config:
    """The stored settings, and the writes that wait for a reply."""

    def __init__(self, page):
        self.page = page
        self.stored = {}
        self.read_error = ""
        self.writes = []
        page.route("**/api/command", self.answer)

    def answer(self, route):
        body = json.loads(route.request.post_data)
        verb, payload = body["verb"], body.get("payload") or {}
        if verb == "config.get":
            error = {"status": "error", "message": self.read_error}
            reply = error if self.read_error else {**OK, "config": self.stored}
            self.fulfill(route, body["id"], reply)
        elif verb in ("config.set", "config.unset"):
            self.writes.append((route, body["id"], f"{verb} {payload['key']} {payload['value']}"))
        else:
            route.continue_()

    @staticmethod
    def fulfill(route, command, reply):
        route.fulfill(status=200, content_type="application/json", body=json.dumps({"id": command, **reply}))

    def sent(self):
        """The writes that wait, once the page had time to send them."""
        self.page.wait_for_timeout(200)
        return [sent for _, _, sent in self.writes]

    def reply(self, reply, **stored):
        """Store `stored`, then answer the oldest write; `OFFLINE` drops it."""
        self.sent()
        self.stored.update({key.replace("__", "."): value for key, value in stored.items()})
        route, command, _ = self.writes.pop(0)
        if reply is OFFLINE:
            route.abort()
        else:
            self.fulfill(route, command, reply)
        self.page.wait_for_timeout(200)


def section(page, name):
    page.locator(".settings-navitem", has=page.get_by_text(name, exact=True)).click()


def emit(page, name):
    page.evaluate("(name) => { window.dispatchEvent(new CustomEvent(name)); }", name)
    page.wait_for_timeout(300)


def toasts(page):
    return page.evaluate("() => window.__toasts.splice(0)")


def typing(page, config):
    section(page, "Branch & Git")
    page.fill(BRANCH, "first")
    page.press(BRANCH, "Enter")
    page.press(BRANCH, "End")
    page.type(BRANCH, "-second")
    config.reply(OK, base_branch="first")
    shown = page.input_value(BRANCH)
    check("text typed during a save stays", shown == "first-second", repr(shown))
    page.press(BRANCH, "Tab")
    sent = config.sent()
    check("the typed text is saved when the field is left", sent == ["config.set base_branch first-second"], f"{sent}")
    config.reply({"status": "error", "message": "a run holds the lock"})
    shown = page.input_value(BRANCH)
    check("a refusal shows the stored text", shown == "first", repr(shown))


def quick_clicks(page, config):
    section(page, "Claude")
    page.click(NAME)
    page.click(NAME)
    sent = config.sent()
    check("the second save waits for the first", sent == [f"config.set {NAME[5:].replace('-', '.')} true"], f"{sent}")
    config.reply(OK, claude__console_name=True)
    check("the last click stays on the screen", not page.is_checked(NAME))
    config.reply(OK, claude__console_name=False)
    check("the last click is the stored value", not page.is_checked(NAME))


def lost_answer(page, config):
    toasts(page)
    page.click(NAME)
    config.reply(OFFLINE, claude__console_name=True)
    said = toasts(page)
    check("a change that was stored shows after a lost answer", page.is_checked(NAME))
    check("the words say it may be saved", said == ["The daemon did not answer. The change may have been saved."], f"{said}")


def unlisted_model(page, config):
    config.stored["claude.plan_model"] = "claude-opus-5-6"
    emit(page, "workbench:panels-reread")
    page.select_option(MODEL, "sonnet")
    config.reply({"status": "error", "message": "a run holds the lock"})
    shown = page.input_value(MODEL)
    check("a refusal shows a stored model that the list does not have", shown == "claude-opus-5-6", repr(shown))
    page.select_option(MODEL, "sonnet")
    page.select_option(MODEL, "opus")
    config.reply(OK, **{"claude__plan_model": "sonnet"})
    between = page.input_value(MODEL)
    config.reply(OK, **{"claude__plan_model": "opus"})
    shown = page.input_value(MODEL)
    check("a list keeps the last choice while it saves", between == shown == "opus", f"{between!r} {shown!r}")


def unreadable_number(page, config, engine):
    config.stored["claude.console_context_limit"] = 250000
    emit(page, "workbench:panels-reread")
    toasts(page)
    page.click(LIMIT)
    page.press(LIMIT, "ControlOrMeta+a")
    page.keyboard.type(UNREADABLE[engine])
    unreadable = page.evaluate("(s) => document.querySelector(s).validity.badInput", LIMIT)
    page.press(LIMIT, "Tab")
    sent, said, shown = config.sent(), toasts(page), page.input_value(LIMIT)
    good = unreadable and sent == [] and said == ["Enter a number."] and shown == "250000"
    check("a number the browser cannot read is not sent", good, f"{sent} {said} {shown!r}")


def emptied_number(page, config):
    page.fill(LIMIT, "")
    page.press(LIMIT, "Tab")
    sent = config.sent()
    check("an emptied number removes the setting", sent == ["config.unset claude.console_context_limit "], f"{sent}")
    config.reply(OK, **{"claude__console_context_limit": None})
    page.click(LIMIT)
    page.keyboard.type("-")
    page.press(LIMIT, "Tab")
    sent, said = config.sent(), toasts(page)
    left = page.evaluate("(s) => document.querySelector(s).validity.badInput", LIMIT)
    good = not left and sent == [] and said == ["Enter a number."]
    check("text that is no number leaves an empty field empty", good, f"{left} {sent} {said}")


def failed_read(page, config):
    config.read_error = "settings.json is not JSON"
    emit(page, "workbench:panels-reread")
    again = page.get_by_role("button", name="Try again").and_(page.locator(".settings-unread .btn"))
    again.scroll_into_view_if_needed()
    os.makedirs(SHOTS, exist_ok=True)
    page.screenshot(path=os.path.join(SHOTS, "wb_settings_unread.png"))
    check("a failed read disables the fields and offers Try again", page.is_disabled(NAME) and again.is_visible())
    config.read_error = ""
    again.click()
    page.wait_for_timeout(300)
    check("Try again reads the settings", page.is_enabled(NAME) and not again.is_visible())


def closed_project(page, config):
    config.stored["events.url"] = "https://sink.example.test"
    emit(page, "workbench:panels-reread")
    before = page.input_value("#set-events-url")
    page.evaluate("() => Alpine.store('projects').followOpen(null)")
    page.wait_for_timeout(300)
    after = page.input_value("#set-events-url")
    check("closing the project clears its values", before != "" and after == "", f"{before!r} {after!r}")


def labels(page):
    bare = page.evaluate(
        "() => [...document.querySelectorAll('.settings-content [id^=set-]')]"
        ".filter((el) => el.labels.length !== 1).map((el) => el.id)"
    )
    check("each control has one label", bare == [], f"{bare}")


def run(page, engine, slug):
    config = Config(page)
    page.evaluate(
        "(slug) => { window.__toasts = []; Alpine.store('modals').toast = (m) => { window.__toasts.push(m); };"
        " Alpine.store('projects').followOpen(slug); }",
        slug,
    )
    emit(page, "workbench:settings-open")
    labels(page)
    typing(page, config)
    quick_clicks(page, config)
    lost_answer(page, config)
    unlisted_model(page, config)
    unreadable_number(page, config, engine)
    emptied_number(page, config)
    failed_read(page, config)
    closed_project(page, config)


def scratch_project(env):
    """Register a scratch repository."""
    folder = tempfile.mkdtemp(prefix="wbsettings_repo_")
    subprocess.run(["git", "init", "-q"], cwd=folder, check=True, capture_output=True)
    subprocess.run([EXE, "daemon", "add", folder], env=env, check=True, capture_output=True)


def main():
    engine = sys.argv[1] if len(sys.argv) > 1 else "chromium"
    build()
    port, store = free_port(), tempfile.mkdtemp(prefix="wbsettings_")
    base = f"http://127.0.0.1:{port}"
    env = scratch_env(store)
    first_page.name_daemon(EXE, env)
    scratch_project(env)
    daemon = start_daemon(port, store)
    try:
        check("daemon listening", wait_listening(base + "/api/session"))
        with sync_playwright() as pw:
            browser = getattr(pw, engine).launch()
            page = browser.new_page(viewport={"width": 1400, "height": 900})
            first_page.hide_neighbor_bar(page)
            page.goto(base + "/")
            page.wait_for_function("() => window.Alpine?.store('projects')?.projects.length > 0", timeout=20000)
            slug = page.evaluate("() => { const s = Alpine.store('projects'); return s.repoRef(s.projects[0]); }")
            run(page, engine, slug)
            browser.close()
    finally:
        stop(daemon)
    print(f"\n{sum(results)}/{len(results)} checks passed in {engine}")
    sys.exit(0 if all(results) and len(results) == CHECKS else 1)


if __name__ == "__main__":
    main()
