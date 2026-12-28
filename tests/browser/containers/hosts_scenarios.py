"""The scenarios of the Containers tab with more than one host.

The peers are on this machine: a second scratch daemon, which reaches the same
real engines, a stub that has no containers route (an older Ralphy), and a
descriptor with no listener. Scenario m is the host headers; n is the detail,
the operations, the errors, the log and the shell of a container of the peer;
o is a peer that stops answering.
"""

import http.server
import json
import shutil
import tempfile
import threading
import urllib.request
from pathlib import Path

import detail_scenarios as detail

PEER_ID = "01ARZ3NDEKTSV4RRFFQ69G5FB1"
OLD_ID = "01ARZ3NDEKTSV4RRFFQ69G5FB3"
GONE_ID = "01ARZ3NDEKTSV4RRFFQ69G5FB2"
TOKEN = "containers-check-peer-token"


def describe(store, daemon_id, environment, port, protocol):
    peers = Path(store) / "peers"
    peers.mkdir(exist_ok=True)
    fields = {
        "daemon_id": daemon_id, "name": environment, "avatar": "x", "address": "127.0.0.1",
        "environment": environment, "os": "linux", "token": TOKEN,
    }
    lines = [f"{key} = {json.dumps(value)}" for key, value in fields.items()]
    lines += [f"port = {port}", f"protocol_version = {protocol}"]
    (peers / f"{daemon_id}.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")


def old_peer(protocol):
    """A reachable peer that answers 404 on the containers route."""

    class Stub(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.0"

        def log_message(self, *_):
            pass

        def do_GET(self):
            hello = {"daemon_id": OLD_ID, "name": "old", "avatar": "x",
                     "environment": "Linux: older", "protocol_version": protocol}
            answers = {"/api/peer/hello": hello, "/api/repos": [], "/api/sessions?local=1": []}
            body = json.dumps(answers.get(self.path, {})).encode()
            self.send_response(200 if self.path in answers else 404)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Stub)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def host(page, label):
    return page.locator(".containers-hosts", has=page.locator(".env-group", has_text=label))


def pick(page, label, name):
    close = page.locator(".containers-detail .containers-detail-close")
    if close.is_visible():
        close.click()
    host(page, label).locator(".container-row", has=page.get_by_text(name, exact=True)).click()
    page.wait_for_function(
        "(name) => document.querySelector('.containers-detail-name')?.textContent === name", arg=name
    )


def audit(store):
    path = Path(store) / "daemon-audit.jsonl"
    return path.read_text(encoding="utf-8") if path.is_file() else ""


def sessions(port):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/sessions?local=1", timeout=10) as reply:
        return json.load(reply)


def scenario_hosts(page, check, shots):
    for label in ("peer", "Linux: older", "Linux: gone"):
        host(page, label).wait_for(state="visible", timeout=30000)
    old = host(page, "Linux: older").locator(".containers-host-note")
    check("m an older peer asks for an update", old.inner_text() == "Update Ralphy on this computer.")
    gone = host(page, "Linux: gone")
    note = gone.locator(".containers-host-note").inner_text()
    check("m a peer that never answered says so", note == "No answer: the list of this host is not shown.", note)
    check("m and has no age", gone.locator(".containers-host-last").inner_text() == "")
    named = page.locator(".container-name", has_text="ralphy-check-api")
    check("m one name on two hosts is two rows", named.count() == 2, str(named.count()))
    pick(page, "peer", "ralphy-check-api")
    selected = page.locator(".container-row.selected").count()
    check("m one row is selected", selected == 1, str(selected))
    page.screenshot(path=str(shots / "containers-hosts-live.png"))


def scenario_actions(page, check, peer, main_store, shots):
    peer_store, port = peer
    pick(page, "peer", "ralphy-check-db")
    # The scenarios of this daemon's own containers wrote lines of their own.
    before = audit(main_store).count("engine.container.stop")
    page.locator(".containers-action", has_text="Stop").click()
    start = page.locator(".containers-action", has_text="Start")
    start.wait_for(state="visible", timeout=60000)
    said = audit(peer_store)
    check("n the peer stops its container and writes the line", "engine.container.stop" in said, said[-300:])
    check("n the daemon of the page writes none", audit(main_store).count("engine.container.stop") == before)
    start.click()
    page.locator(".containers-action", has_text="Stop").wait_for(state="visible", timeout=60000)

    pick(page, "peer", detail.PORT)
    page.locator(".containers-action", has_text="Start").click()
    more = page.locator(".containers-detail .more-detail .btn:visible")
    more.wait_for(state="visible", timeout=30000)
    more.click()
    text = page.locator(".containers-detail .more-detail-text:visible").inner_text()
    check("n More detail has the text of the peer's engine", "already" in text, text)

    pick(page, "peer", detail.FAILS)
    page.locator(".containers-detail-tabs .seg-btn", has_text="Overview").click()
    page.locator(".containers-code-logs:visible").click()
    log = page.locator(".containers-log")
    lines = detail.until(page, lambda: "cannot read /etc/app.conf" in log.inner_text())
    check("n View logs shows the log of the peer's container", lines, log.inner_text()[-200:])
    page.screenshot(path=str(shots / "containers-hosts-logs.png"))

    pick(page, "peer", "ralphy-check-api")
    page.locator(".containers-detail-tabs .seg-btn", has_text="Overview").click()
    page.locator(".containers-shell").click()
    screen = lambda: detail.screen(page)  # noqa: E731
    detail.until(page, lambda: "#" in screen())
    detail.type_line(page, "echo peer-$((1400+26))")
    check("n a shell on the peer answers", detail.until(page, lambda: "peer-1426" in screen()), screen()[-300:])
    check("n the peer runs it", len(sessions(port)) == 1, str(sessions(port)))
    with page.expect_response(lambda r: "/api/sessions/close" in r.url) as closed:
        page.locator(".tab", has_text="ralphy-check-api \u00b7 shell").locator(".tab-close").click()
    check("n the close names the peer", f"daemon={PEER_ID}" in closed.value.url, closed.value.url)
    ended = detail.until(page, lambda: not sessions(port) and not detail.of_shells("docker", "ralphy-check-api"), 20)
    check("n and closing the tab ends it there", ended, str(sessions(port)))


def scenario_lost(page, check, daemon, stop, shots):
    page.locator('.rail button[title="Containers"]').click()
    close = page.locator(".containers-detail .containers-detail-close")
    if close.is_visible():
        close.click()
    stop(daemon)
    peer = host(page, "peer")
    peer.locator(".containers-host-note").wait_for(state="visible", timeout=45000)
    note = peer.locator(".containers-host-note").inner_text()
    check("o a lost peer says no answer", note == "No answer: the list of this host is not shown.", note)
    last = peer.locator(".containers-host-last").inner_text()
    check("o with the age of its last list", last.startswith("Last list "), last)
    check("o and shows no container", peer.locator(".container-row").count() == 0)
    page.screenshot(path=str(shots / "containers-hosts.png"))


def run(browser, base, main_store, check, shots, tools):
    """`tools` are `start_daemon`, `stop`, `wait_listening`, `free_port`, `ready` and `errors_of`
    of the main check, and `protocol`."""
    peer_store = tempfile.mkdtemp(prefix="wb1426_peer_")
    (Path(peer_store) / "daemon.toml").write_text(
        f'id = "{PEER_ID}"\nname = "peer"\navatar = "x"\n', encoding="utf-8"
    )
    port = tools["free_port"]()
    log = open(Path(peer_store) / "daemon.log", "w", encoding="utf-8")
    daemon = tools["start_daemon"](port, peer_store, log, {"RALPHY_DAEMON_TOKEN": TOKEN})
    stub = old_peer(tools["protocol"])
    try:
        check("m the peer daemon answers", tools["wait_listening"](f"http://127.0.0.1:{port}/"))
        describe(main_store, PEER_ID, "Linux: peer", port, tools["protocol"])
        describe(main_store, OLD_ID, "Linux: older", stub.server_address[1], tools["protocol"])
        describe(main_store, GONE_ID, "Linux: gone", tools["free_port"](), tools["protocol"])
        page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
        errors = tools["errors_of"](page)
        page.goto(base)
        tools["ready"](page)
        page.locator('.rail button[title="Containers"]').click()
        scenario_hosts(page, check, shots)
        scenario_actions(page, check, (peer_store, port), main_store, shots)
        scenario_lost(page, check, daemon, tools["stop"], shots)
        unexpected = [e for e in errors if not any(code in e for code in ("401", "409", "50"))]
        check("o the page logs no error", not unexpected, str(unexpected[:5]))
    finally:
        tools["stop"](daemon)
        stub.shutdown()
        log.close()
        shutil.rmtree(peer_store, ignore_errors=True)
