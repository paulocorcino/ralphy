"""The console of a peer comes back in an open page, with no reload (#1621).

Two REAL daemons on scratch stores: the main one serves the page, and a peer
hosts the project and runs `session_test_child` as the agent. The console's
record is on the desk of the main daemon. Both restarts are of the peer only.

Claims (one PASS/FAIL line each):
  - a console that was active starts again with the peer
  - the open page shows it with no reload, in the same conversation
  - there is one session and one window
  - Always on can be turned on, and the peer keeps it
  - the peer starts it with the main daemon off, and still keeps it
  - 0 pageerror

Scratch stores only. Every process is stopped by its own handle, NEVER by name.

Run: python tests/browser/console/wb_console_peer_comes_back_1621.py   (exit 0 = all pass)
"""

import json
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wb_console_restart_peer_down_904 as h  # noqa: E402

RECORD = "w-peer"
WIN = f"[...document.querySelectorAll('.session-window')].find((w) => w._deskId === '{RECORD}')"
RECT = h.rect_toml(40.0, 40.0, 700.0, 420.0)
CLAIMS = 9


def desk_toml(ref):
    return (
        f'[[windows]]\nid = "{RECORD}"\nrepo = "{ref}"\nagent = "claude"\nkind = "agent"\n'
        f"max = false\nts = 100\n{RECT}\n"
    )


def consoles(store):
    """The kept consoles, or [] while the file is absent or replaced."""
    try:
        text = (store / "consoles" / "custody.json").read_text(encoding="utf-8")
        return json.loads(text)["consoles"]
    except (OSError, ValueError):
        return []


def until(read, timeout=30):
    deadline = time.time() + timeout
    value = read()
    while not value and time.time() < deadline:
        time.sleep(0.2)
        value = read()
    return value


def live(store, after=0):
    """The running console of the record in a session newer than `after`."""
    return next((c for c in consoles(store) if not c["ended"] and c["session"] > after), None)


def give_a_turn(store, conversation):
    """What Claude Code reports of a finished turn: the console can continue."""
    status = next(iter((store / "sessions").rglob("*.jsonl")))
    with open(status, "a", encoding="utf-8") as out:
        for event in ({"event": "SessionStart", "source": "startup"}, {"event": "UserPromptSubmit"}, {"event": "Stop"}):
            line = {**event, "session_id": conversation, "ts": "2026-12-30T10:00:00-03:00"}
            out.write(json.dumps(line) + "\n")
    until(lambda: (live(store) or {}).get("conversation", {}).get("can_continue"))


def first_start(page):
    page.goto(page.base, wait_until="domcontentloaded")
    page.wait_for_selector("[x-data]", timeout=10000)
    page.evaluate("() => Alpine.store('tabs').activate('consoles')")
    page.wait_for_function(f"() => {h.PEER}?.state === 'reachable'", timeout=30000)
    page.wait_for_function(f"() => {WIN}?.querySelector('.session-reconnect')?.offsetParent", timeout=20000)
    page.evaluate(f"() => {WIN}.querySelector('.session-reconnect').click()")
    page.wait_for_function(f"() => {WIN}?._term?.sessionId != null", timeout=30000)


def restart(procs, peer, store, port):
    """Stop the peer the way a restart does, and start it again."""
    env = h.env_for(store, h.TOKEN)
    h.subprocess.run([str(h.EXE), "daemon", "stop", "--yes"], env=env, check=True, capture_output=True)
    peer.wait(timeout=30)
    again = h.start(store, port, h.TOKEN)
    procs.append(again)
    return again


def run(page, procs, peer_store, peer_port):
    thrown = []
    page.on("pageerror", lambda e: thrown.append(str(e)))
    h.first_page.hide_neighbor_bar(page)
    first_start(page)
    page.evaluate("() => { window.__same_page = true; }")
    first = until(lambda: live(peer_store))
    conversation = first["conversation"]["id"]
    give_a_turn(peer_store, conversation)

    # It was active: it comes back without Always on.
    peer = restart(procs, procs[0], peer_store, peer_port)
    second = until(lambda: live(peer_store, first["session"]))
    h.check("an active console starts with the peer", second is not None)
    shown = f"() => {WIN}?._term?.sessionId === {second['session'] if second else -1}"
    try:
        page.wait_for_function(shown, timeout=60000)
        came_back = page.evaluate("() => window.__same_page === true")
    except Exception as e:  # the claim below reports it
        print("  ", str(e).splitlines()[0], page.evaluate(f"() => {WIN}?.innerText"), flush=True)
        came_back = False
    h.check("the open page shows it with no reload", came_back)
    h.check("the conversation is the same", bool(second) and second["conversation"]["id"] == conversation)
    windows = page.evaluate("() => document.querySelectorAll('.session-window').length")
    h.check("one session and one window", (len(consoles(peer_store)), windows) == (1, 1), f"windows={windows}")

    toggle = page.evaluate(f"() => {{ const t = {WIN}._sleepItem().toggle; return [t.disabled, t.title]; }}")
    h.check("Always on can be turned on", toggle[0] is False, str(toggle))
    page.evaluate(f"() => {WIN}._sleepItem().toggle.set(true)")
    kept = until(lambda: any(c.get("always_on_by") for c in consoles(peer_store)), 15)
    h.check("the peer keeps it", bool(kept))

    # The main daemon is off: the peer starts it alone.
    h.stop(procs[1])
    restart(procs, peer, peer_store, peer_port)
    third = until(lambda: live(peer_store, second["session"] if second else 0))
    h.check("the peer starts it with the main daemon off", third is not None)
    same = bool(third) and third["conversation"]["id"] == conversation
    h.check("it keeps Always on and the conversation", same and bool(third.get("always_on_by")))
    h.check("0 pageerror", not thrown, f"got={thrown}")


def main():
    h.build()
    main_port, peer_port = h.free_port(), h.free_port()
    main_store = Path(tempfile.mkdtemp(prefix="wb_1621_main_"))
    peer_store = Path(tempfile.mkdtemp(prefix="wb_1621_peer_"))
    repo = h.seed_repo()
    h.desk_toml = desk_toml
    h.seed(main_store, peer_store, peer_port, repo)
    procs = []
    try:
        procs.append(h.start(peer_store, peer_port, h.TOKEN))
        procs.append(h.start(main_store, main_port))
        if not (h.listening(peer_port, 30) and h.listening(main_port, 30)):
            print("FAIL a daemon did not start", flush=True)
            sys.exit(1)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            page = browser.new_page(viewport=h.VIEW)
            page.base = f"http://127.0.0.1:{main_port}/"
            run(page, procs, peer_store, peer_port)
            browser.close()
    finally:
        for proc in procs:
            h.stop(proc)
        for path in (main_store, peer_store, repo):
            shutil.rmtree(path, ignore_errors=True)

    # The count floor: an early exit must not report success on a few checks.
    ok = all(h.results) and len(h.results) == CLAIMS
    print(f"\n{sum(h.results)}/{len(h.results)} checks passed", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
