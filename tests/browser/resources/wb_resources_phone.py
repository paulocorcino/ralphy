"""Browser check: the load summary and the Resources tab on a phone.

One Playwright pass, 390 x 844 with touch, over a REAL daemon on a SCRATCH
`RALPHY_DAEMON_DIR`, on a port this script finds free.

Scenario a  the load summary shows the disks, and with eight of them (put in
            the store by this script) three and a button for the others
Scenario b  the tab opens on the list at the full width, with no Detach
Scenario c  a tap on an item shows its chart in place of the list, and "All"
            shows the list again
Scenario d  no sub-tab is wider than the screen
Scenario e  on a wide screen the list and the chart show together

Screenshots: .ralphy/screenshots/resources-phone-*.png
The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/resources/wb_resources_phone.py   (exit 0 = all pass)
"""

import sys
import tempfile

from playwright.sync_api import sync_playwright

from wb_resources_popup_1455 import (
    SHOT_DIR,
    baptize,
    build,
    check,
    errors_of,
    free_port,
    results,
    start_daemon,
    stop,
    wait_listening,
)

EIGHT_DISKS = """() => {
  const machine = Alpine.store('machine');
  const total = 100 * 1024 ** 3;
  const volumes = [50, 10, 90, 20, 70, 30, 40, 60].map((used, i) => ({
    mount: 'CDEFGHIJ'[i] + ':', total, free: total * (100 - used) / 100, unknown: {},
  }));
  machine.summaries = { local: { ...machine.summaries.local, volumes } };
}"""


def shot(page, name):
    page.screenshot(path=str(SHOT_DIR / f"resources-phone-{name}.png"))


def fits(page, name, selector):
    over = page.evaluate(
        "(s) => { const e = document.querySelector(s);"
        " return [e.scrollWidth - e.clientWidth, Math.round(e.getBoundingClientRect().right - innerWidth)]; }",
        selector,
    )
    check(f"d {name} fits the screen", over[0] <= 0 and over[1] <= 0, f"too wide by: {over}")


def scenario_summary(page):
    if not page.locator(".machine-meter").first.is_visible():
        page.locator(".rail button[title*='Projects']").first.click()
    page.locator(".machine-meter").first.click()
    disks = page.locator(".machine-summary-label", has_text="Disk")
    disks.first.wait_for(state="visible", timeout=15000)
    # The daemon reads its disks first 60 s after it starts: until then one row says why.
    check("a the summary has its disk row", disks.count() >= 1, str(disks.all_inner_texts()))
    shot(page, "1-summary")
    page.evaluate(EIGHT_DISKS)
    more = page.locator(".machine-summary-more").first
    more.wait_for(state="visible")
    check("a with eight disks, three show", disks.all_inner_texts() == ["Disk E:", "Disk G:", "Disk J:"], str(disks.all_inner_texts()))
    check("a the button counts the others", more.inner_text() == "+5 disks", more.inner_text())
    shot(page, "2-eight-disks")
    more.click()
    page.evaluate(EIGHT_DISKS)
    page.wait_for_timeout(100)
    check("a and shows them all", disks.count() == 8, str(disks.count()))


def scenario_tab(page):
    page.locator(".machine-summary-expand").first.click()
    page.wait_for_function("() => document.querySelectorAll('.resources-item').length > 2", timeout=15000)
    page.wait_for_timeout(3000)
    shot(page, "3-list")
    items, main = page.locator(".resources-items"), page.locator(".resources-main")
    check("b the list shows and the chart does not", items.is_visible() and not main.is_visible())
    check("b no Detach", not page.locator(".resources-detach").is_visible())
    fits(page, "the toolbar", ".resources-bar")
    fits(page, "the list", ".resources-items")
    page.locator(".resources-item").first.tap()
    page.wait_for_timeout(1500)
    shot(page, "4-chart")
    check("c a tap shows the chart in place of the list", main.is_visible() and not items.is_visible())
    fits(page, "the chart", ".resources-main")
    width = page.locator(".resources-chart canvas").first.bounding_box()["width"]
    check("c the chart uses the width", width > 250, str(width))
    page.locator(".resources-back").tap()
    check("c All shows the list again", items.is_visible() and not main.is_visible())


def scenario_tables(page):
    for name, row in (("Top consumers", ".top-row"), ("Ports", ".ports-row")):
        page.locator(".resources-bar .seg-btn", has_text=name).tap()
        page.wait_for_selector(row, timeout=30000)
        page.wait_for_timeout(6000 if row == ".top-row" else 500)
        shot(page, "5-top" if row == ".top-row" else "6-ports")
        fits(page, name, ".resources-top" if row == ".top-row" else ".resources-ports")


def scenario_wide(page):
    page.locator(".resources-bar .seg-btn", has_text="Performance").tap()
    page.set_viewport_size({"width": 1280, "height": 800})
    page.wait_for_timeout(500)
    both = page.locator(".resources-items").is_visible() and page.locator(".resources-main").is_visible()
    check("e a wide screen shows both", both and not page.locator(".resources-back").is_visible())


def main():
    build()
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb_phone_store_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    daemon = start_daemon(port, store)
    try:
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            context = browser.new_context(
                viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True, device_scale_factor=2
            )
            page = context.new_page()
            page_errors = errors_of(page)
            page.goto(base)
            page.wait_for_selector("[x-data]", timeout=15000)
            # The scratch daemon sees the operator's own daemon as another account.
            page.add_style_tag(content=".neighbor-bar { display: none !important; }")
            page.wait_for_timeout(1500)
            scenario_summary(page)
            scenario_tab(page)
            scenario_tables(page)
            scenario_wide(page)
            # The desk asks `/api/setup`, which a named daemon answers with 401.
            desk_errors = [e for e in page_errors if "401" not in e]
            check("the page logs no other error", not desk_errors, str(desk_errors[:3]))
            browser.close()
    finally:
        stop(daemon)
    print(f"{sum(results)}/{len(results)} passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
