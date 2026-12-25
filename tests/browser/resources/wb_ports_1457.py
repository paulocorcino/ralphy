"""Browser check: the Ports sub-tab of the Resources tab of this machine.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. The daemon listens on that port, so its own row
must be in the table.

Scenario a  the Ports sub-tab lists the listening ports, and the row of the
            daemon's own port offers Open, linking http://localhost:<port>
Scenario b  the search by port number keeps the row of the daemon and hides
            the rows with other ports
Scenario c  the page logs no error (a CSP refusal shows up here)
Scenario d  the system ports are hidden and counted, and the box shows them
Scenario e  a listener of this script on IPv4 and IPv6 is one row, with its
            connection and what its process uses
Scenario f  a narrow tab hides the usage columns, and the table fits its tab

Screenshot, to compare with docs/design-system/resources/06-ports.png:
.ralphy/screenshots/1457-06-ports.png

It needs a normal user (as root on Linux no port is of the system) and IPv6.
The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/resources/wb_ports_1457.py   (exit 0 = all pass)
"""

import re
import socket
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


def scenario_system(page):
    box = page.locator(".ports-system input")
    label = page.locator(".ports-system").inner_text().strip()
    hidden = page.evaluate(f"() => {PORTS}.rows().some((r) => r.system)")
    check("d the box counts the system ports", re.fullmatch(r"Show system ports \([1-9]\d*\)", label), label)
    check("d the box is off, and no system port shows", not box.is_checked() and not hidden)
    before = page.locator(".ports-row").count()
    box.check()
    page.wait_for_timeout(200)
    after = page.locator(".ports-row").count()
    check("d the box shows them", after > before, f"{before} -> {after}")
    kinds = page.evaluate(f"() => [...new Set({PORTS}.rows().map((r) => r.type))].sort()")
    check("d TCP and UDP ports are listed", kinds == ["TCP", "UDP"], str(kinds))
    page.screenshot(path=str(SHOT_DIR / "1457-06-ports-system.png"))
    box.uncheck()


def scenario_socket(page):
    """A listener of this script with one connection, IPv4 and IPv6."""
    with socket.create_server(("127.0.0.1", 0)) as v4:
        number = v4.getsockname()[1]
        with socket.create_server(("::1", number), family=socket.AF_INET6), socket.create_connection(
            ("127.0.0.1", number)
        ):
            one = f"{PORTS}.rows().filter((r) => r.port === '{number}')"
            page.wait_for_function(f"() => {one}[0]?.cpu.text.endsWith('%')", timeout=40000)
            rows = page.evaluate(f"() => {one}")
    check("e the two sockets are one row", len(rows) == 1, str(len(rows)))
    row = rows[0]
    check("e it counts the connection", row["connections"]["text"] == "1", str(row["connections"]))
    check("e with the memory of the process", row["memory"]["text"].endswith("MB"), str(row["memory"]))
    check("e Access is Local", row["access"] == "Local", row["accessTitle"])
    check("e the title names the program", "python" in row["about"] and "Running for" in row["about"], row["about"])


def scenario_narrow(page):
    """The width of the table, with the box on: the longest rows."""
    page.locator(".ports-system input").check()
    for width, usage in [(1440, True), (1300, False), (1040, False), (900, False), (720, False)]:
        page.set_viewport_size({"width": width, "height": 900})
        page.wait_for_timeout(300)
        over = page.evaluate(
            "() => { const e = document.querySelector('.resources-ports');"
            " return [e.clientWidth, e.scrollWidth - e.clientWidth]; }"
        )
        check(f"f at {width} the table fits", over[1] <= 0, f"width, too wide by: {over}")
        shown = page.locator("th.ports-usage").first.is_visible()
        check(f"f at {width} the usage shows: {usage}", shown == usage)
    page.screenshot(path=str(SHOT_DIR / "1457-06-ports-narrow.png"))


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
            scenario_system(page)
            scenario_socket(page)
            scenario_narrow(page)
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
