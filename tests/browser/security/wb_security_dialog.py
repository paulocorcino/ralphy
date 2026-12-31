"""The Security dialog tells the truth before it closes a door.

One scratch daemon, over its own `RALPHY_DAEMON_DIR` on a free port of
127.0.0.1. The script checks in Chromium, in this order:

1. A state read that fails shows the reason and no control; "Try again" shows
   the controls. A second opening shows no control before its own read.
2. With an app linked and the login off, the row of the app is on screen. A
   replaced token gives a line with the command that prints the new one.
3. A password change warns first, then goes to the login page, which asks for
   the password. The password is typed with spaces around it.
4. After a log off, no typed password and no code prompt is there.
5. A login that ended elsewhere gives the login page, not "Code rejected".
6. With a public name, the removal says that the login stays on and asks no code.
7. With `require-token`, "Off" is disabled, and a direct request is refused
   before the code, with no login ended. Removing the app says that no browser
   can open Ralphy, before the code. A no changes nothing. After a yes the
   dialog says that this browser has no access, and the daemon answers 401. The
   commands stay after "Try again" and after a new opening.
8. The remedy that the dialog names works: `ralphy daemon setup`, then a new
   start of the daemon. "Try again" then shows the login page.

The daemon is stopped through its own subprocess handle, never by name.

Run: python tests/browser/security/wb_security_dialog.py   (exit 0 = pass)
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import first_page  # noqa: E402
from wb_csp_connect import EXE, REPO_ROOT, Totp, check, post_form, results, scratch_env, stop, wait_listening  # noqa: E402

SHOT_DIR = os.path.join(REPO_ROOT, ".ralphy", "screenshots")
CARDS = ".security-modal .sec-login, .security-modal .sec-switch-row, .security-modal .sec-advanced"
STATE = "**/api/security/state"
PASSWORD = " two words "
WAY_BACK = "ralphy daemon setup”, then “ralphy daemon restart"


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def start(port, env):
    proc = subprocess.Popen(
        [EXE, "daemon", "--port", str(port)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    )
    if not wait_listening(f"http://127.0.0.1:{port}/api/session"):
        stop(proc)
        sys.exit("FAIL the daemon does not answer")
    return proc


def status_of(base, path):
    try:
        with urllib.request.urlopen(base + path, timeout=5) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code


def shot(page, name):
    page.screenshot(path=os.path.join(SHOT_DIR, f"security-dialog-{name}.png"))


def open_page(page, base):
    page.goto(base + "/")
    page.wait_for_function("() => window.Alpine && document.querySelector('.security-dialog')", timeout=30000)


def open_dialog(page):
    page.evaluate("window.dispatchEvent(new CustomEvent('workbench:security-open'))")
    page.wait_for_selector(".security-modal", state="visible")


def visible_cards(page):
    return page.locator(CARDS).filter(visible=True).count()


def failed_read(page):
    page.route(STATE, lambda route: route.fulfill(status=500, body=""))
    open_dialog(page)
    error = page.get_by_text("Could not read the security settings: the daemon refused (500).")
    error.wait_for(timeout=5000)
    check("a failed read shows no control", visible_cards(page) == 0, visible_cards(page))
    shot(page, "read-failed")
    page.unroute(STATE)
    page.get_by_role("button", name="Try again").click()
    page.wait_for_selector(".security-modal .sec-login", state="visible", timeout=10000)
    check("Try again shows the controls", visible_cards(page) == 4 and not error.is_visible(), visible_cards(page))


def close_dialog(page):
    page.locator(".security-modal .modal-foot").get_by_role("button", name="Done").click()
    page.wait_for_selector(".security-modal", state="hidden")


def reopened(page):
    held = []
    page.route(STATE, lambda route: held.append(route))
    close_dialog(page)
    open_dialog(page)
    page.get_by_text("Loading the security settings").wait_for(timeout=5000)
    check("a second opening shows no control before its read", visible_cards(page) == 0, visible_cards(page))
    held[0].continue_()
    page.wait_for_selector(".security-modal .sec-login", state="visible")
    page.unroute(STATE)


def replace_token(page, base, totp, env):
    page.locator(".sec-advanced summary").click()
    page.get_by_role("button", name="Replace token…").click()
    page.get_by_role("button", name="Replace token", exact=True).click()
    give_code(page, totp)
    page.get_by_text("The token was replaced.").wait_for(timeout=10000)
    shot(page, "token-replaced")
    said = subprocess.run([EXE, "daemon", "describe", "--with-token"], env=env, check=True, capture_output=True).stdout
    check("the command that the line names prints a token", bool(json.loads(said).get("token")))


def give_code(page, totp):
    page.locator(".step-up input").fill(totp.fresh())
    page.locator(".step-up").get_by_role("button", name="Confirm").click()


def log_off_forgets(page, totp):
    open_dialog(page)
    page.get_by_role("button", name="Change", exact=True).click()
    fields = page.locator(".sec-login-items")
    fields.get_by_placeholder("Current password").fill(PASSWORD)
    fields.get_by_placeholder("New password").fill("another")
    app_row(page).click()
    page.get_by_role("button", name="Remove app").click()
    page.wait_for_selector(".step-up", state="visible")
    page.evaluate("void Alpine.store('connection').logOff()")
    log_in(page, totp, PASSWORD)
    open_dialog(page)
    page.wait_for_selector(".security-modal .sec-login", state="visible")
    check("no code prompt after a log off", not page.locator(".step-up").is_visible())
    page.get_by_role("button", name="Change", exact=True).click()
    typed = [fields.get_by_placeholder(name).input_value() for name in ("Current password", "New password")]
    check("no typed password after a log off", typed == ["", ""])


def login_ended_elsewhere(page, base, totp):
    app_row(page).click()
    page.get_by_role("button", name="Remove app").click()
    check("the login ends in another place", page.request.post(base + "/api/logout").ok)
    give_code(page, totp)
    page.wait_for_selector(".login-gate", state="visible", timeout=10000)
    check("an ended login closes the dialog", not page.locator(".security-modal").is_visible())
    log_in(page, totp, PASSWORD)


def public_name(page, env):
    toml = os.path.join(env["RALPHY_DAEMON_DIR"], "daemon.toml")
    with open(toml, encoding="utf8") as f:
        before = f.read()
    with open(toml, "w", encoding="utf8") as f:
        f.write('allowed_hosts = ["ralphy.example.com"]\n' + before)
    open_dialog(page)
    page.get_by_text("Ralphy has a public name, so the login stays on.").first.wait_for(timeout=5000)
    app_row(page).click()
    page.get_by_text("ralphy daemon install --no-allowed-host").wait_for(timeout=5000)
    asked = page.locator(".step-up").is_visible() or page.locator(".wb-confirm").is_visible()
    check("a public name asks nothing before it says no", not asked)
    shot(page, "public-name")
    close_dialog(page)
    with open(toml, "w", encoding="utf8") as f:
        f.write(before)


def off_is_locked(page):
    open_dialog(page)
    page.get_by_text("Ralphy asks for an access token").wait_for(timeout=5000)
    check("Off is disabled", page.locator(".sec-login-seg").get_by_role("button", name="Off").is_disabled())
    shot(page, "off-locked")
    ask = """async () => {
      const body = new URLSearchParams({ enable: "false", code: "000000" });
      const off = await fetch("/api/security/require-login", { method: "POST", body });
      return [off.status, (await (await fetch("/api/session")).json()).authed];
    }"""
    answer = page.evaluate(ask)
    check("a direct Off is refused before the code, and the login stays", answer == [409, True], answer)
    close_dialog(page)


def app_row(page):
    return page.get_by_role("button", name="Remove the authenticator app")


def log_in(page, totp, password=""):
    page.wait_for_selector(".login-gate", state="visible", timeout=10000)
    if password:
        field = page.locator(".login-gate input[type=password]")
        check("the login page asks for the password", field.is_visible())
        field.fill(password)
    page.locator(".login-otp-box").first.fill(totp.fresh())
    if password:
        page.get_by_role("button", name="Log in").click()
    page.wait_for_selector(".login-gate", state="hidden", timeout=15000)


def change_password(page, totp):
    open_dialog(page)
    page.get_by_role("button", name="Add password").click()
    # Raises when the warning does not show.
    page.get_by_text("Every browser must log in again, this one too.").wait_for(timeout=5000)
    check("the warning is there before the change", True)
    fields = page.locator(".sec-login-items")
    fields.get_by_placeholder("New password").fill(PASSWORD)
    fields.get_by_placeholder("Confirm password").fill(PASSWORD)
    shot(page, "password")
    fields.get_by_role("button", name="Save").click()
    page.wait_for_selector(".login-gate", state="visible", timeout=20000)
    check("the dialog is closed", not page.locator(".security-modal").is_visible())
    log_in(page, totp, PASSWORD)
    check("the password works as it was typed", True)


def remove_app(page, base, totp):
    open_dialog(page)
    app_row(page).click()
    question = page.get_by_text("The login turns off, and no browser can open Ralphy.")
    question.wait_for(timeout=5000)
    code_asked = page.locator(".step-up").is_visible()
    check("the warning comes before the code", not code_asked)
    shot(page, "remove-app")
    page.get_by_role("button", name="Cancel").filter(visible=True).last.click()
    question.wait_for(state="hidden")
    check("a no keeps the app", app_row(page).is_visible() and not page.locator(".step-up").is_visible())
    app_row(page).click()
    page.get_by_role("button", name="Remove app").click()
    give_code(page, totp)
    page.get_by_text("This browser has no access to Ralphy now.").wait_for(timeout=10000)
    check("no control shows after the removal", visible_cards(page) == 0, visible_cards(page))
    shot(page, "locked-out")
    check("the daemon refuses this browser", page.request.get(base + "/").status == 401)
    way_back = page.locator(".security-modal").get_by_text(WAY_BACK)
    with page.expect_response(STATE):
        page.get_by_role("button", name="Try again").click()
    page.wait_for_timeout(500)
    check("Try again keeps the commands", way_back.is_visible())
    close_dialog(page)
    with page.expect_response(STATE):
        open_dialog(page)
    page.wait_for_timeout(500)
    check("a new opening keeps the commands", way_back.is_visible())


def main():
    os.makedirs(SHOT_DIR, exist_ok=True)
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    store = tempfile.mkdtemp(prefix="wbsec_")
    env = dict(scratch_env(store), RALPHY_EVENTS_DIR=tempfile.mkdtemp(prefix="wbsec_events_"))
    first_page.name_daemon(EXE, env)
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    proc = start(port, env)
    try:
        totp = Totp(post_form(base, "/api/security/totp/enroll", {})["uri"])
        assert post_form(base, "/api/security/totp/confirm", {"code": totp.fresh()})["confirmed"]
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_context(viewport={"width": 1300, "height": 900}).new_page()
            page.set_default_timeout(15000)
            first_page.hide_neighbor_bar(page)
            open_page(page, base)
            failed_read(page)
            check("the app shows with the login off", app_row(page).is_visible())
            shot(page, "login-off")
            reopened(page)
            replace_token(page, base, totp, env)
            page.locator(".sec-login-seg").get_by_role("button", name="On", exact=True).click()
            log_in(page, totp)
            change_password(page, totp)
            log_off_forgets(page, totp)
            login_ended_elsewhere(page, base, totp)
            public_name(page, env)
            subprocess.run([EXE, "daemon", "require-token", "on"], env=env, check=True, capture_output=True)
            off_is_locked(page)
            remove_app(page, base, totp)

            # A name, an avatar, three wrong codes (the app stays linked), no password.
            answers = "\n1\n000000\n000000\n000000\n\n"
            subprocess.run([EXE, "daemon", "setup"], env=env, input=answers.encode(), check=True, capture_output=True)
            check("the setup alone does not open the page", status_of(base, "/") == 401)
            stop(proc)
            # On Windows the browser tries a closed port for about 2 s.
            with page.expect_event("requestfailed", lambda r: r.url.endswith("/api/security/state")):
                page.get_by_role("button", name="Try again").click()
            page.wait_for_timeout(500)
            way_back = page.locator(".security-modal").get_by_text(WAY_BACK)
            check("a stopped daemon keeps the commands", way_back.is_visible())
            proc = start(port, env)
            check("after a new start the login page is there", status_of(base, "/") == 200)
            page.get_by_role("button", name="Try again").click()
            page.wait_for_selector(".login-gate", state="visible", timeout=10000)
            check("Try again shows the login page", not page.locator(".security-modal").is_visible())
            browser.close()
    finally:
        stop(proc)
    print(f"\n{sum(results)}/{len(results)} checks passed")
    sys.exit(0 if results and all(results) else 1)


if __name__ == "__main__":
    main()
