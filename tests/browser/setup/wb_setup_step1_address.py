"""Once the setup page has loaded, the address and the history hold no setup
code.

A scratch daemon, as in `wb_setup_step1.py`, whose helpers this script
uses. Chromium opens the setup link; once step 1 shows, the script reads
`location.href`, then walks back through every entry of the history and
forward again, and checks that no address holds `#setup=`. It never prints
an address: one that failed would hold the code.

Run: python tests/browser/setup/wb_setup_step1_address.py   (exit 0 = all pass)
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wb_setup_step1 import check, open_setup, scratch_run, setup_link  # noqa: E402


def history_addresses(page):
    """The address of each history entry, from the current one back to the
    first, and forward again to the current one."""
    length = page.evaluate("history.length")
    seen = [page.evaluate("location.href")]
    for _ in range(length - 1):
        page.go_back()
        seen.append(page.url)
    for _ in range(length - 1):
        page.go_forward()
        seen.append(page.url)
    return length, seen


def address(pw, base, store, _daemon):
    browser = pw.chromium.launch()
    try:
        page = browser.new_page()
        if not open_setup(page, setup_link(base, store)):
            check("the setup link shows step 1", False)
            return
        href_clean = "#setup=" not in page.evaluate("location.href")
        length, seen = history_addresses(page)
        holding = sum("#setup=" in a for a in seen)
        if href_clean and holding == 0 and length >= 1:
            check("the address holds no setup code", True, f"({length} history entries)")
        else:
            check("the address", False, f"location clean={href_clean} entries={length} holding the code={holding}")
    finally:
        browser.close()


if __name__ == "__main__":
    scratch_run(address)
