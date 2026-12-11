"""The setup bar and the Finish setup item lead back to a pending setup, and a
dismiss ends them on every page.

A scratch daemon runs over its own `RALPHY_DAEMON_DIR`, on a port of 7258-7266
that does not answer when the script starts, with its first-run setup pending.
Two pages of a throwaway browser profile open the ADE with no setup cookie. Each
shows the bar, and the account menu shows Finish setup. A dismiss in the first
page hides the bar and the item in both pages.

The setup code is a secret: the script never reads, prints or sends it. The
daemon is stopped through its own handle, never by name.

Run: python tests/browser/setup/wb_setup_bar.py   (exit 0 = all pass)
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wb_setup_step1 import SHOTS, check, scratch_run  # noqa: E402

BAR = ".neighbor-bar:has-text('The setup of this daemon is not finished')"
ITEM = ".account-menu .setup-item"
WAIT_MS = 15000


def open_page(browser, base):
    """A page of its own browser context, so it holds no cookie of another page."""
    page = browser.new_context(viewport={"width": 1200, "height": 800}).new_page()
    page.goto(base + "/")
    return page


def bar_shown(page, shown):
    """True once the bar is visible (`shown`) or hidden (not `shown`)."""
    try:
        page.wait_for_selector(BAR, state="visible" if shown else "hidden", timeout=WAIT_MS)
        return True
    except Exception as e:  # noqa: BLE001
        print(f"the bar did not become {'visible' if shown else 'hidden'}: {type(e).__name__}", flush=True)
        return False


def item_shown(page, shown):
    """Open the account menu and read whether the Finish setup item shows."""
    page.locator(".avatar-btn").click()
    try:
        page.wait_for_selector(".account-menu", state="visible", timeout=WAIT_MS)
        return page.locator(ITEM).is_visible() == shown
    finally:
        page.keyboard.press("Escape")
        page.locator("body").click(position={"x": 700, "y": 400})


def bar_check(pw, base, store, daemon):
    browser = pw.chromium.launch()
    try:
        first = open_page(browser, base)
        second = open_page(browser, base)
        check("the bar shows on two pages", bar_shown(first, True) and bar_shown(second, True))
        check("the menu shows Finish setup", item_shown(first, True))
        os.makedirs(SHOTS, exist_ok=True)
        first.screenshot(path=os.path.join(SHOTS, "wb_setup_bar.png"))
        first.locator(".avatar-btn").click()
        first.locator(ITEM + " >> text=Dismiss the setup").click()
        both = bar_shown(first, False) and bar_shown(second, False)
        gone = item_shown(first, False) and item_shown(second, False)
        check("dismiss hides the bar on every page", both and gone)
    finally:
        browser.close()


if __name__ == "__main__":
    scratch_run(bar_check)
