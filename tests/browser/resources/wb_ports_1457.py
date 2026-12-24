"""Browser check: the Ports sub-tab of the Resources tab of this machine.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. The daemon listens on that port, so its own row
must be in the table.

Scenario a  the Ports sub-tab lists the listening ports, and the row of the
            daemon's own port offers Open, linking http://localhost:<port>
Scenario b  the search by port number keeps the row of the daemon and hides
            the rows with other ports
Scenario c  the page logs no error (a CSP refusal shows up here)

Screenshot, to compare with docs/design-system/resources/06-ports.png:
.ralphy/screenshots/1457-06-ports.png

The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/resources/wb_ports_1457.py   (exit 0 = all pass)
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
    open_resources,
    results,
    start_daemon,
    stop,
    wait_listening,
)

sys.stdout.reconfigure(encoding="utf-8")

PORTS = "Alpine.$data(document.querySelector('.resources-ports'))"


def scenario_rows(page, port):
    page.locator(".resources-bar .seg-btn", has_text="Ports").click()
    page.wait_for_function(f"() => {PORTS}.rows().length > 0", timeout=20000)
    rows = page.evaluate(f"() => {PORTS}.rows().map((r) => r.port)")
    check("a the table lists ports", len(rows) > 0, str(rows[:8]))
    check("a the daemon's own port is listed", str(port) in rows, str(rows[:8]))
    own = page.locator(".ports-row", has=page.locator(".ports-port", has_text=str(port))).first
    link = own.locator(".ports-open")
    check("a its row offers Open", link.is_visible())
    check(
        "a Open links to localhost",
        link.get_attribute("href") == f"http://localhost:{port}",
        str(link.get_attribute("href")),
    )
    check("a and no Copy address on that row", not own.locator(".ports-copy").is_visible())
    page.screenshot(path=str(SHOT_DIR / "1457-06-ports.png"))


def scenario_search(page, port):
    page.locator(".ports-search").fill(str(port))
    shown = page.evaluate(f"() => {PORTS}.rows().map((r) => r.port)")
    check("b the search keeps the matching port", str(port) in shown, str(shown))
    check("b and hides the others", all(str(port) in p for p in shown), str(shown))
    page.locator(".ports-search").fill("")


def main():
    build()
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1457_store_")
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
            context = browser.new_context(viewport={"width": 1440, "height": 900})
            page = context.new_page()
            page_errors = errors_of(page)
            open_resources(page, base)
            scenario_rows(page, port)
            scenario_search(page, port)
            # The desk asks `/api/setup`, which a named daemon answers with 401.
            desk_errors = [e for e in page_errors if "401" not in e]
            check("c the page logs no other error", not desk_errors, str(desk_errors[:3]))
            browser.close()
    finally:
        stop(daemon)
    print(f"{sum(results)}/{len(results)} passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
