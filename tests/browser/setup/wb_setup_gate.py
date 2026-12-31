"""On a shared host the setup page arms the login first, then goes on.

A scratch daemon runs over its own `RALPHY_DAEMON_DIR` (see
`wb_setup_step1.py`), started the way a shared host starts it: the
require-login marker and an access token are in the store before the first
start, and it binds every network (`--bind 0.0.0.0`), so its bind policy asks
for the bearer. No authenticator seed is set. The script checks that
`GET /api/repos` answers 401, that the page with no setup link shows only the
code page (the gate needs no bearer), then types the code from
`<store>/setup-code`, checks that step 1 shows the daemon's name, sets a
password and the authenticator app in step 2 with a code it computes from the
enrolment reply, logs in on the ADE's login and checks that the page shows
step 3.

The setup code, the password, the access token and the authenticator seed are
secrets: the script never prints them, nor an error text that could hold
them. The daemon is stopped through its own handle, never by name.

Run: python tests/browser/setup/wb_setup_gate.py   (exit 0 = all pass)
"""

import os
import secrets
import shutil
import subprocess
import sys
import tempfile
import time

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wb_setup_step1 as base_check  # noqa: E402
from wb_csp_connect import Totp, stop, wait_listening  # noqa: E402
from wb_setup_steps import press, status_of, step_text  # noqa: E402

check = base_check.check
PAGE = ".setup-page"
LOGIN = ".login-gate"


def wait_step(page, n):
    page.wait_for_function(
        "(n) => document.querySelector('.setup-steps-text')?.textContent.includes('Step ' + n)",
        arg=n,
        timeout=30000,
    )


def read_code(store):
    with open(os.path.join(store, "setup-code"), encoding="utf-8") as f:
        return f.read().strip()


def code_page_only(page):
    page.wait_for_selector(f"{PAGE} input.setup-input[type=password]", state="visible", timeout=30000)
    steps_hidden = not page.locator(f"{PAGE} .setup-steps").is_visible()
    login_hidden = not page.locator(LOGIN).is_visible()
    return steps_hidden and login_hidden


def arm_factors(page, password):
    """Step 2: a password and the authenticator app. Returns the TOTP helper."""
    page.locator(f"{PAGE} input[placeholder='Password']").fill(password)
    page.locator(f"{PAGE} input[placeholder='Same password again']").fill(password)
    no_login = page.locator(f"{PAGE} input[name=setup-login][value=none]").is_visible()
    skip = page.locator(f"{PAGE} .setup-actions button", has_text="Skip").is_visible()
    check("the login cannot be skipped on the gate", not no_login and not skip, f"No login={no_login} Skip={skip}")
    with page.expect_response(lambda r: r.url.endswith("/api/security/totp/enroll")) as info:
        page.locator(f"{PAGE} button", has_text="Show the QR code").click()
    totp = Totp(info.value.json()["uri"])
    # The step of now, not the one before: the password and a new trade of the
    # code come before the confirm, and the step before may end meanwhile.
    totp.last = int(time.time()) // totp.period
    page.locator(f"{PAGE} input[placeholder='000000']").fill(totp.at(totp.last))
    press(page, "Continue")
    return totp


def log_in(page, totp, password):
    page.wait_for_selector(LOGIN, state="visible", timeout=30000)
    page.wait_for_selector(PAGE, state="hidden", timeout=15000)
    # A new step of now: the daemon refuses the step the confirm used.
    while int(time.time()) // totp.period <= totp.last:
        time.sleep(1)
    totp.last = int(time.time()) // totp.period
    code = totp.at(totp.last)
    boxes = page.locator(f"{LOGIN} .login-otp-box")
    for i, digit in enumerate(code):
        boxes.nth(i).fill(digit)
    field = page.locator(f"{LOGIN} input[type=password]")
    if field.count() > 0 and field.is_visible():
        field.fill(password)
    page.locator(f"{LOGIN} .login-btn").click()


def gate(pw, base, store, daemon):
    before = status_of(base + "/api/repos")
    check("the gate refuses the project list before the setup", before == 401, f"answered {before}")
    password = secrets.token_urlsafe(12)
    browser = pw.chromium.launch()
    reached = "the page"
    os.makedirs(base_check.SHOTS, exist_ok=True)
    try:
        page = browser.new_page(viewport={"width": 1200, "height": 800})
        page.goto(base + "/")
        check("only the code page shows", code_page_only(page))
        page.locator(f"{PAGE} input.setup-input").fill(read_code(store))
        page.locator(f"{PAGE} button[type=submit]").click()
        reached = "step 1"
        wait_step(page, 1)
        name = page.locator(f"{PAGE} input.setup-input[type=text]")
        page.wait_for_function(
            "(s) => document.querySelector(s)?.value !== ''",
            arg=f"{PAGE} input.setup-input[type=text]",
            timeout=15000,
        )
        check("step 1 shows the daemon's name", name.input_value() != "")
        name.fill("kiln")
        press(page, "Continue")
        reached = "step 2"
        wait_step(page, 2)
        totp = arm_factors(page, password)
        reached = "the login"
        log_in(page, totp, password)
        reached = "step 3"
        wait_step(page, 3)
        page.screenshot(path=os.path.join(base_check.SHOTS, "wb_setup_gate.png"))
        shown = page.locator(PAGE).is_visible() and "Project" in step_text(page)
        check("the gate arms the login and the setup goes on", shown, step_text(page))
    except Exception as e:  # noqa: BLE001
        # A Playwright error can quote a typed secret: only its type is printed.
        page.screenshot(path=os.path.join(base_check.SHOTS, "wb_setup_gate_failed.png"))
        check("the gated setup ran to step 3", False, f"{type(e).__name__} before {reached}")
    finally:
        browser.close()


def shared_host_store(store):
    """The require-login marker and an access token, as a shared host has them
    before its first start: a network bind with no token does not start."""
    os.makedirs(store, exist_ok=True)
    with open(os.path.join(store, "daemon-require-login"), "w", encoding="utf-8"):
        pass
    with open(os.path.join(store, "daemon-token"), "w", encoding="utf-8") as f:
        f.write(secrets.token_hex(32))


def start_shared_daemon(port, store):
    """A first start over `store` that binds every network."""
    return subprocess.Popen(
        [base_check.EXE, "daemon", "--port", str(port), "--bind", "0.0.0.0"],
        env=base_check.scratch_env(store),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def main():
    base_check.build()
    port = base_check.free_port()
    base = f"http://127.0.0.1:{port}"
    store = tempfile.mkdtemp(prefix="wbsetupgate_")
    shared_host_store(store)
    daemon = start_shared_daemon(port, store)
    try:
        check("daemon listening", wait_listening(base + "/api/session"))
        with sync_playwright() as pw:
            gate(pw, base, store, daemon)
    finally:
        stop(daemon)
        shutil.rmtree(store, ignore_errors=True)
    results = base_check.results
    print(f"\n{sum(results)}/{len(results)} checks passed")
    sys.exit(0 if results and all(results) else 1)


if __name__ == "__main__":
    main()
