"""A pending setup opens on its own on every page that needs no code, and a
dismiss ends it on every page.

A scratch daemon runs over its own `RALPHY_DAEMON_DIR`, on a port of 7258-7266
that does not answer when the script starts, with its first-run setup pending.
Two pages of a throwaway browser profile open the ADE with no setup cookie and
no code. Each opens the setup page at step 1. The first page
posts the dismiss that the account menu posts. Both pages then show the ADE with
no action there, and so does the first page after a reload: no setup page, no
bar and no Finish setup item. When the bar shows is tested in `wb-setup-bar.test.mjs`.

The setup code is a secret: the script never reads, prints or sends it. The
daemon is stopped through its own handle, never by name.

Run: python tests/browser/setup/wb_setup_bar.py   (exit 0 = all pass)
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wb_setup_step1 import SHOTS, check, scratch_run  # noqa: E402

PAGE = ".setup-page"
BAR = ".neighbor-bar:has-text('The setup of this daemon is not finished')"
ITEM = ".account-menu .setup-item"
WAIT_MS = 15000


def open_page(browser, base):
    """A page of its own browser context, so it holds no cookie of another page."""
    page = browser.new_context(viewport={"width": 1200, "height": 800}).new_page()
    page.goto(base + "/")
    return page


def becomes(page, selector, state):
    """True once `selector` is `state` ("visible" or "hidden")."""
    try:
        page.wait_for_selector(selector, state=state, timeout=WAIT_MS)
        return True
    except Exception as e:  # noqa: BLE001
        print(f"{selector} did not become {state}: {type(e).__name__}", flush=True)
        return False


def at_step_1(page):
    return becomes(page, f"{PAGE} .setup-steps-text:has-text('Step 1 of 4')", "visible")


def ade_only(page):
    """The ADE with no trace of the setup: the account menu opens under no page."""
    if not (becomes(page, PAGE, "hidden") and becomes(page, BAR, "hidden")):
        return False
    page.locator(".avatar-btn").click()
    page.wait_for_selector(".account-menu", state="visible", timeout=WAIT_MS)
    return not page.locator(ITEM).is_visible() and not page.locator(BAR).is_visible()


def bar_check(pw, base, store, daemon):
    browser = pw.chromium.launch()
    try:
        first = open_page(browser, base)
        second = open_page(browser, base)
        check("two pages with no code open the setup", at_step_1(first) and at_step_1(second))
        os.makedirs(SHOTS, exist_ok=True)
        first.screenshot(path=os.path.join(SHOTS, "wb_setup_bar.png"))
        status = first.evaluate("async () => (await fetch('/api/setup/dismiss', { method: 'POST' })).status")
        check("a page dismisses the setup", status == 200, f"answered {status}")
        check("the dismiss closes the setup on every page", ade_only(first) and ade_only(second))
        with first.expect_response(lambda r: r.url.endswith("/api/setup/status")):
            first.reload()
        check("a reload shows the ADE with no setup", ade_only(first))
    finally:
        browser.close()


if __name__ == "__main__":
    scratch_run(bar_check)
