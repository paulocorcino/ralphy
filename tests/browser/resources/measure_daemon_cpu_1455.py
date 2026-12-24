"""Measure: the CPU a daemon uses with no page, and with a Resources view open.

Not a pass or fail check. It starts a daemon on a SCRATCH `RALPHY_DAEMON_DIR`,
on a port it finds free, and reads the CPU time of that daemon's PID (user +
system, with psutil) over two windows of 60 s each:

  1. no page: nothing is connected;
  2. a view open: one browser page shows the Resources tab of this machine,
     on Performance with CPU selected (`--view performance`, the default), or
     on Top consumers (`--view top`), which reads the process table each 5 s.

It prints each number as a share of one logical processor and of the whole
machine. The daemon is stopped by its own subprocess handle, never by name.

Run: python tests/browser/resources/measure_daemon_cpu_1455.py [--exe <path>] [--seconds 60]
     [--view performance|top]
The default binary is target/release/ralphy (build it with
`cargo build --release -p ralphy-cli --bin ralphy`).
"""

import argparse
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import psutil
from playwright.sync_api import sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parent))
from wb_resources_popup_1455 import (  # noqa: E402
    baptize,
    free_port,
    open_resources,
    scratch_env,
    stop,
    wait_listening,
)

REPO_ROOT = Path(__file__).resolve().parents[3]
RELEASE = REPO_ROOT / "target" / "release" / ("ralphy.exe" if os.name == "nt" else "ralphy")
SETTLE_S = 10


def cpu_seconds(proc):
    t = proc.cpu_times()
    return t.user + t.system


def measure(proc, seconds, wait=time.sleep):
    """The CPU seconds `proc` used over `seconds` of wall time, waited by `wait`."""
    start_cpu, start_wall = cpu_seconds(proc), time.monotonic()
    wait(seconds)
    return cpu_seconds(proc) - start_cpu, time.monotonic() - start_wall


def report(label, used, wall):
    one = 100.0 * used / wall
    whole = one / psutil.cpu_count(logical=True)
    print(f"{label}: {used:.2f} s CPU in {wall:.1f} s = {one:.2f} % of one logical processor, "
          f"{whole:.3f} % of the machine", flush=True)


def open_top(page):
    """Choose the Top consumers sub-tab and wait for the first rows."""
    page.locator(".resources-bar .seg-btn", has_text="Top consumers").click()
    page.wait_for_selector(".resources-top .top-row", timeout=30000)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", default=str(RELEASE))
    parser.add_argument("--seconds", type=float, default=60.0)
    parser.add_argument("--view", choices=("performance", "top"), default="performance")
    args = parser.parse_args()
    store = tempfile.mkdtemp(prefix="wb1455_cpu_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    daemon = subprocess.Popen(
        [args.exe, "daemon", "--port", str(port)],
        env=scratch_env(store),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        if not wait_listening(base):
            print("the daemon did not answer", flush=True)
            return 1
        proc = psutil.Process(daemon.pid)
        print(f"daemon pid {daemon.pid}, {args.exe}, {psutil.cpu_count(logical=True)} logical processors",
              flush=True)
        time.sleep(SETTLE_S)
        report("no page", *measure(proc, args.seconds))
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            frames = []
            page.on("websocket", lambda ws: ws.on("framereceived", lambda _f: frames.append(1)))
            open_resources(page, base)
            if args.view == "top":
                open_top(page)
            page.wait_for_timeout(SETTLE_S * 1000)
            before = len(frames)
            # Playwright's own wait, so the page's frames are counted meanwhile.
            used, wall = measure(proc, args.seconds, lambda s: page.wait_for_timeout(s * 1000))
            report("Top consumers open" if args.view == "top" else "Performance open", used, wall)
            print(f"the page received {len(frames) - before} socket frames meanwhile", flush=True)
            browser.close()
    finally:
        stop(daemon)
    return 0


if __name__ == "__main__":
    sys.exit(main())
