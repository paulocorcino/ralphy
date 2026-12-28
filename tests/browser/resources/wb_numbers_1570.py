"""Browser check: the numbers of the page are in the format of the browser.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, in a
browser of each language. The daemon reads this machine, so the check looks at
the form of a number and not at its value.

Scenario a  the load summary shows amounts with the decimal mark of the language
Scenario b  the threads of Performance are in groups of the language, and Top
            consumers has its decimal mark
Scenario c  the page logs no error

Screenshots: .ralphy/screenshots/1570-<language>-summary.png and
1570-<language>-performance.png.

Run: python tests/browser/resources/wb_numbers_1570.py   (exit 0 = all pass)
"""

import re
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

# The decimal mark and the group mark of each language.
MARKS = {"en-US": (".", ","), "pt-BR": (",", ".")}


def decimals(text):
    """Every number with one decimal digit in `text`, by its mark."""
    return re.findall(r"\d([.,])\d(?!\d)", text)


def view(browser, base, language):
    mark, group = MARKS[language]
    context = browser.new_context(viewport={"width": 1280, "height": 800}, locale=language)
    page = context.new_page()
    errors = errors_of(page)
    page.goto(base)
    page.add_style_tag(content=".neighbor-bar { display: none !important; }")
    meter = page.locator(".machine-meter").first
    meter.wait_for(state="visible", timeout=15000)
    meter.click()
    summary = page.locator(".machine-summary").first
    summary.wait_for(state="visible", timeout=15000)
    page.wait_for_timeout(2500)
    text = summary.inner_text()
    marks = decimals(text)
    check(f"a {language} the load summary", marks and set(marks) == {mark}, repr(text[:160]))
    page.screenshot(path=str(SHOT_DIR / f"1570-{language}-summary.png"))
    page.locator(".machine-summary-expand").first.click()
    page.wait_for_selector(".resources-tab .resources-item", timeout=15000)
    page.wait_for_timeout(2500)
    notes = "\n".join(page.locator(".resources-stat-note").all_inner_texts())
    threads = re.search(r"(\S+) threads in total", notes)
    grouped = threads and re.fullmatch(rf"\d{{1,3}}({re.escape(group)}\d{{3}})*", threads[1])
    check(f"b {language} the threads are in groups", grouped, repr(notes))
    page.screenshot(path=str(SHOT_DIR / f"1570-{language}-performance.png"))
    page.get_by_role("tab", name="Top consumers").click()
    page.wait_for_timeout(5500)
    marks = decimals("\n".join(page.locator("td.top-num").all_inner_texts()))
    check(f"b {language} Top consumers", marks and set(marks) == {mark}, str(marks[:8]))
    # The scratch daemon answers 401 for its first setup.
    errors = [e for e in errors if "/api/setup" not in e and "401" not in e]
    check(f"c {language} the page logs no error", not errors, str(errors))
    context.close()


def main():
    build()
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1570_store_")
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
            for language in MARKS:
                view(browser, base, language)
            browser.close()
    finally:
        stop(daemon)
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
