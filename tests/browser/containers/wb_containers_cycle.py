"""Browser check: the whole life of one container, on each engine of this machine.

The same steps (`cycle_scenarios.py`) run on Docker, on WSL containers and on Podman, through
the buttons of the real page. Each line prints what was expected and what came; the last lines
are a table, engine x step. An engine that is not here is SKIPPED with the reason, and a run
with a skipped engine ends with code 2: it is no pass.

Podman is in a WSL distribution, so it is reached through a peer daemon there, as the operator
reaches it. Build this commit in the Linux home first and give its path:

    git archive HEAD | wsl -d Ubuntu-22.04 --cd ~ -- bash -c \
        'mkdir -p ralphy-check-cycle && tar -x -C ralphy-check-cycle'
    wsl -d Ubuntu-22.04 --cd ~ -- bash -lc 'cd ralphy-check-cycle && cargo build -p ralphy-cli'

Run: python tests/browser/containers/wb_containers_cycle.py [docker|wslc|podman|masked|all]
       --exe target/debug/ralphy.exe
       --peer-exe /home/<user>/ralphy-check-cycle/target/debug/ralphy [--distro Ubuntu-22.04]
       --masked <container>

`--masked` names a container of the person in Docker with a PASSWORD in its environment. The
check only reads it: no operation, no shell, no screenshot, and no value in any output.

Every object has the label `ralphy.check=1426` and a name that starts with
`ralphy-check-cycle-`, and is removed by its ID only when it has both. An image is removed only
when the check pulled it. Screenshots: .ralphy/screenshots/containers-1426/cycle-<engine>-*.png
"""

import argparse
import html
import json
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

import cycle_scenarios as cycle
import hosts_scenarios as hosts
import tabs_scenarios as tabs
from wb_containers_1426 import LABEL, SHOTS, labels, ready
from wb_resources_popup_1455 import REPO_ROOT, baptize, errors_of, free_port, scratch_env, stop, wait_listening

ENGINES = ("docker", "wslc", "podman")
PEER_START = """
store=$(mktemp -d /tmp/ralphy-check-peer-XXXXXX); mkdir "$store/none"
printf 'id = "%s"\\nname = "peer"\\navatar = "x"\\n' {id} > "$store/daemon.toml"
echo "$store"; echo $$
export RALPHY_DAEMON_DIR=$store RALPHY_DAEMON_TOKEN={token} RUST_LOG=debug
export RALPHY_USAGE_DIR=$store/none RALPHY_CLAUDE_PROJECTS_DIR=$store/none RALPHY_CODEX_DIR=$store/none
export RALPHY_KIMI_DIR=$store/none RALPHY_KIMI_CODE_DIR=$store/none RALPHY_OPENCODE_DB=$store/none/none.db
exec {exe} daemon --port {port} > "$store/daemon.log" 2>&1 < /dev/null
"""


def run(argv, **options):
    return subprocess.run(argv, capture_output=True, encoding="utf-8", errors="replace", stdin=subprocess.DEVNULL, **options)


class Engine:
    """The own program of one engine, for what the page does not do."""

    def __init__(self, key, distro):
        self.key = key
        # `-e` starts no shell, so nothing in the arguments is expanded.
        self.linux = ["wsl", "-d", distro, "--cd", "~", "-e"]
        self.argv = [*self.linux, "podman"] if key == "podman" else [key]

    def missing(self, peer_exe):
        """Why the engine is not here, or ""."""
        if shutil.which(self.argv[0]) is None:
            return f"{self.argv[0]} is not installed"
        if self.key == "podman" and not peer_exe:
            return "no --peer-exe was given"
        answer = run([*self.argv, "ps", "-q"] if self.key != "wslc" else ["wslc", "list", "-q"])
        return "" if answer.returncode == 0 else f"the engine does not answer (exit {answer.returncode})"

    def run(self, *args):
        done = run([*self.argv, *args])
        if done.returncode != 0:
            raise RuntimeError(f"{self.key} {args[0]} ended with {done.returncode}: {done.stderr.strip()[-300:]}")
        return done.stdout.strip()

    def inspect(self, ref, *kind):
        """The facts of an object, or `None` when it is not there."""
        done = run([*self.argv, *kind, "inspect", ref])
        found = json.loads(done.stdout or "[]") if done.returncode == 0 else []
        return found[0] if found else None

    def processes(self, container):
        """The command lines in the container; a `Z` is dead, and `sleep 1` comes and goes."""
        # `wslc exec` refuses a container that it does not know as running, so the engine is asked.
        argv = ["wslc", "system", "session", "run", "docker"] if self.key == "wslc" else self.argv
        done = run([*argv, "exec", container, "ps", "-o", "stat,args"], check=True)
        rows = [line.split(None, 1) for line in done.stdout.splitlines()[1:]]
        short = ("ps -o stat,args", "sleep 1", "sleep 2")
        return [args.strip() for stat, args in rows if stat[0] != "Z" and args.strip() not in short]

    def usable(self, container):
        """Whether the own program of the engine runs something in the container."""
        return run([*self.argv, "exec", container, "true"]).returncode == 0

    def recover(self, container):
        """Stops the container in its engine and starts it with the engine's own program."""
        run([*(["wslc", "system", "session", "run", "docker"] if self.key == "wslc" else self.argv), "stop", container])
        self.run("start", container)

    def reach(self, port):
        """What the container says on its published port, on the machine of the engine."""
        said = ""
        for _ in range(10):
            try:
                if self.key == "podman":
                    said = run([*self.linux, "nc", "-w", "2", "127.0.0.1", str(port)]).stdout.strip()
                else:
                    with socket.create_connection(("127.0.0.1", port), timeout=2) as link:
                        said = link.recv(100).decode().strip()
            except OSError as problem:
                said = f"no answer: {type(problem).__name__}"
            if said and not said.startswith("no answer"):
                break
            time.sleep(0.5)
        return said


class Objects:
    """What the check makes in one engine."""

    def __init__(self, engine):
        self.engine, self.made, self.image = engine, [], cycle.EXPECTED[engine.key]["image"]
        self.prefix = f"ralphy-check-cycle-{engine.key}"
        # What a run that was killed left.
        for part in ("", "-neighbor", "-port", "-ends", "-rm"):
            self.remove_one("container", f"{self.prefix}{part}")
        self.remove_one("network", f"{self.prefix}-net")
        self.remove_one("volume", f"{self.prefix}-data")
        self.pulled = engine.inspect(self.image, "image") is None
        if self.pulled:
            engine.run("pull", self.image)

    def facts(self, kind, ref):
        """(ID, name, labels) of an object, or `None`."""
        found = self.engine.inspect(ref, *([] if kind == "container" else [kind]))
        if found is None:
            return None
        name = (found.get("Name") or found.get("name")).lstrip("/")
        made = found.get("Config", {}).get("Labels") or found.get("Labels") or found.get("args", {}).get("podman_labels")
        return found.get("Id") or name, name, made or {}

    def remove_one(self, kind, ref):
        facts = self.facts(kind, ref)
        if facts is None:
            return
        ident, name, made = facts
        key, value = LABEL.split("=")
        if not name.startswith("ralphy-check-") or made.get(key) != value:
            raise RuntimeError(f"{kind} {name} is not of this check: it stays")
        self.engine.run(*(["rm", "-f"] if kind == "container" else [kind, "rm"]), ident)

    def create(self, name, options, command, verb=("create",)):
        ident = self.engine.run(*verb, "--name", name, *labels(), *options, self.image, *command)
        self.made.append(("container", ident.splitlines()[-1]))

    def ground(self):
        """The network, the volume and the neighbor."""
        net, volume = f"{self.prefix}-net", f"{self.prefix}-data"
        made = self.engine.run("network", "create", *labels(), net)
        self.made.append(("network", net))
        if self.engine.key == "podman":
            # Podman 3.4.4 of Ubuntu 22.04 writes version 1.0.0, which its plugins refuse.
            run([*self.engine.linux, "sed", "-i", "s/\"cniVersion\": \"1.0.0\"/\"cniVersion\": \"0.4.0\"/", made])
        self.engine.run("volume", "create", *labels(), volume)
        self.made.append(("volume", volume))
        self.create(f"{self.prefix}-neighbor", ["--network", net], ["sleep", "1800"], ("run", "-d"))

    def main(self, name, script, ports, variable):
        web, base = ports
        options = [
            "--label", f"ralphy.note={variable[1]}", "-e", "=".join(variable),
            "-v", f"{self.prefix}-data:/data", "--network", f"{self.prefix}-net", "--network-alias", "cycle",
            "-p", f"127.0.0.1:{web}:8080", "-p", f"127.0.0.1:{base}:5432",
        ]
        self.create(name, options, ["sh", "-c", script, "cycle", variable[1]], ("run", "-d"))

    def remove_main(self):
        self.remove_one("container", self.prefix)

    def remove(self):
        # The containers first: they use the volume and the network.
        for kind, ref in sorted(self.made, key=lambda one: one[0]):
            self.remove_one(kind, ref)
        if self.pulled:
            run([*self.engine.argv, "rmi", self.image])
            self.pulled = False

    def left(self):
        return [ref for kind, ref in self.made if self.facts(kind, ref) is not None]


class Daemon:
    """A scratch daemon of this computer, whose log is at the debug level."""

    def __init__(self, exe, prepare):
        self.store, self.port = Path(tempfile.mkdtemp(prefix="wb1426_cycle_")), free_port()
        baptize(self.store)
        prepare(self.store)
        self.file = open(self.store / "daemon.log", "w", encoding="utf-8")
        env = dict(scratch_env(str(self.store)), RUST_LOG="debug")
        self.empty = env["RALPHY_USAGE_DIR"]
        self.process = subprocess.Popen(
            [str(exe), "daemon", "--port", str(self.port)], env=env,
            stdin=subprocess.DEVNULL, stdout=self.file, stderr=self.file,
        )
        self.base = f"http://127.0.0.1:{self.port}/"

    def audit(self):
        return hosts.audit(self.store).splitlines()

    def log(self):
        return (self.store / "daemon.log").read_text(encoding="utf-8", errors="replace")

    def holding(self, text):
        files = [p for p in self.store.rglob("*") if p.is_file() and p.suffix != ".lock"]
        return [p.name for p in files if text.encode() in p.read_bytes()]

    def close(self):
        stop(self.process)
        self.file.close()
        for folder in (self.store, self.empty):
            shutil.rmtree(folder, ignore_errors=True)


class Peer:
    """The scratch daemon in WSL. `host` is the daemon of the page: a value may be in no store
    of the two."""

    def __init__(self, engine, exe):
        self.linux, self.port, self.host = engine.linux, free_port(), None
        self.process = subprocess.Popen(
            [*self.linux, "bash", "-s"], stdin=subprocess.PIPE, stdout=subprocess.PIPE
        )
        start = PEER_START.format(id=hosts.PEER_ID, token=hosts.TOKEN, exe=exe, port=self.port)
        # As bytes: a text pipe on Windows would write CRLF.
        self.process.stdin.write(start.encode())
        self.process.stdin.close()
        self.store, self.pid = (self.process.stdout.readline().decode().strip() for _ in range(2))

    def describe(self, store):
        source = (REPO_ROOT / "crates/ralphy-daemon/src/peer.rs").read_text(encoding="utf-8")
        version = re.search(r"pub const PEER_PROTOCOL_VERSION: u32 = (\d+);", source)
        hosts.describe(store, hosts.PEER_ID, "Linux: peer", self.port, int(version[1]))

    def read(self, name):
        return run([*self.linux, "cat", f"{self.store}/{name}"]).stdout

    def audit(self):
        return self.read("daemon-audit.jsonl").splitlines()

    def log(self):
        return self.read("daemon.log")

    def holding(self, text):
        found = run([*self.linux, "grep", "-rlF", "--", text, self.store]).stdout.split()
        return found + self.host.holding(text)

    def close(self):
        run([*self.linux, "kill", self.pid])
        stop(self.process)
        if self.store.startswith("/tmp/ralphy-check-peer-"):
            run([*self.linux, "rm", "-rf", self.store])


class Board:
    def __init__(self):
        self.step, self.lines, self.skipped = "", [], {}

    def check(self, key, what, expected, actual, ok=None):
        ok = expected == actual if ok is None else bool(ok)
        self.lines.append((key, self.step, ok))
        print(f"[{'PASS' if ok else 'FAIL'}] {key} {self.step}: {what}", flush=True)
        if not ok:
            print(f"       expected {expected}\n       actual   {actual}", flush=True)

    def table(self, wanted):
        steps = [name for name, _ in cycle.STEPS]
        print("\n" + "engine".ljust(8) + "".join(name.ljust(14) for name in steps))
        for key in wanted:
            cells = []
            for step in steps:
                of = [ok for engine, name, ok in self.lines if (engine, name) == (key, step)]
                word = "SKIPPED" if key in self.skipped else "-" if not of else "PASS" if all(of) else f"FAIL {of.count(False)}/{len(of)}"
                cells.append(word.ljust(14))
            print(key.ljust(8) + "".join(cells))
        for key, why in self.skipped.items():
            print(f"{key} SKIPPED: {why}")


def open_page(browser, base):
    page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
    page.set_default_timeout(15000)
    errors, frames = errors_of(page), cycle.watch(page)
    page.goto(base)
    ready(page)
    page.locator('.rail button[title="Containers"]').click()
    page.locator(".container-row").first.wait_for(state="visible", timeout=45000)
    return page, errors, frames


def one_engine(browser, engine, board, daemon, peer):
    objects = Objects(engine)
    try:
        objects.ground()
        page, errors, frames = open_page(browser, daemon.base)
        runs = peer if engine.key == "podman" else daemon
        case = cycle.Case(
            engine, page, board, objects, SHOTS, runs, (free_port(), free_port()), errors, frames, len(runs.audit())
        )
        before = len(daemon.audit())
        cycle.run(case)
        if runs is peer:
            case.check("the daemon of the page wrote no line of them", 0, len(engine_lines(daemon.audit()[before:])))
        page.context.close()
    finally:
        objects.remove()


def engine_lines(lines):
    return [line for line in lines if "engine.container" in line or "console_launch" in line]


def masked(browser, board, daemon, name):
    """A container of the person, read only. Nothing here prints a value or an error text."""
    board.step = "read only"
    check = lambda what, expected, actual: board.check("masked", what, expected, actual)  # noqa: E731
    try:
        variables = json.loads(run(["docker", "inspect", "-f", "{{json .Config.Env}}", name]).stdout)
        secrets = {v.split("=", 1)[1] for v in variables if "PASSWORD" in v.split("=", 1)[0].upper()} - {""}
        check("it has a password variable", True, bool(secrets))
        # As it is, in JSON and in HTML.
        forms = {f for s in secrets for f in (s, json.dumps(s)[1:-1], html.escape(s), html.escape(s, quote=False))}
        page, errors, frames = open_page(browser, daemon.base)
        shown = lambda: any(cycle.in_page(page, f) for f in forms)  # noqa: E731
        brought = lambda: {a for f in forms for a in cycle.answers_with(page, frames, f)}  # noqa: E731
        tabs.pick(page, name)
        for view, ready_when in (("origin", ".containers-run"), ("network", ".containers-nets"), ("stats", ".containers-tile")):
            tabs.tab(page, view)
            page.locator(ready_when).first.wait_for(state="visible", timeout=30000)
            check(f"no value on the page ({view})", False, shown())
        cycle.view(page, "Overview")
        check("no value on the page (overview)", False, shown())
        check("a mark is there", True, cycle.MASK in page.locator(".containers-env-value").all_inner_texts())
        asked = page.evaluate("() => window.__answers.map((a) => a.asked).join(' ')")
        check("list, detail and origin were read", True, "/api/containers/detail" in asked and "/api/containers/origin" in asked)
        check("no answer has a value", True, not brought())
        cycle.shows(page)
        on_page = lambda s: page.evaluate(  # noqa: E731
            "(v) => [...document.querySelectorAll('.containers-env-value')].some((e) => e.textContent === v)", s
        )
        check("Show values gives it", True, all(on_page(s) for s in secrets))
        page.locator(".containers-hide-values").click()
        page.wait_for_timeout(500)
        check("Hide values takes it away", False, shown())
        check("only the reveal brought it", (True, True), (bool(brought()), all("engine.container.reveal" in a for a in brought())))
        check("no file, log or audit line of the daemon has it", True, not any(daemon.holding(f) for f in forms))
        check("the page logs no error", 0, len([e for e in errors if "401" not in e]))
        log = run(["docker", "logs", name])
        held = any(s in log.stdout or s in log.stderr for s in secrets)
        print(f"[INFO] masked: the value is in the container's own log: {'yes' if held else 'no'}")
        page.context.close()
    except Exception as problem:  # noqa: BLE001 - its text can hold the value
        check("the case ends", "no exception", type(problem).__name__)


def main(options):
    only = options.only
    wanted = [key for key in ENGINES if only in ("all", key)]
    board = Board()
    engines = [Engine(key, options.distro) for key in wanted]
    for engine in engines:
        why = engine.missing(options.peer_exe)
        if why:
            board.skipped[engine.key] = why
    engines = [engine for engine in engines if engine.key not in board.skipped]
    SHOTS.mkdir(parents=True, exist_ok=True)
    podman = next((engine for engine in engines if engine.key == "podman"), None)
    peer = Peer(podman, options.peer_exe) if podman else None
    daemon = None
    try:
        daemon = Daemon(options.exe.resolve(), peer.describe if peer else lambda _store: None)
        if peer:
            peer.host = daemon
            board.step = "1 created"
            answers = wait_listening(f"http://127.0.0.1:{peer.port}/")
            board.check("podman", "the peer daemon answers", True, answers)
            if not answers:
                print(f"port {peer.port}, exit code {peer.process.poll()}, its log: {peer.log()[-1500:]}")
        if not wait_listening(daemon.base):
            print("the daemon does not answer")
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            for engine in engines:
                one_engine(browser, engine, board, daemon, peer)
            if options.masked and only in ("all", "masked"):
                masked(browser, board, daemon, options.masked)
            browser.close()
    finally:
        for one in (daemon, peer):
            if one is not None:
                one.close()
    good = [ok for _, _, ok in board.lines]
    of_masked = [ok for key, _, ok in board.lines if key == "masked"]
    if of_masked:
        print(f"masked: {sum(of_masked)}/{len(of_masked)} checks passed")
    print(f"{sum(good)}/{len(good)} checks passed")
    board.table(wanted)
    return 1 if not good or not all(good) else 2 if board.skipped else 0


if __name__ == "__main__":
    asked = argparse.ArgumentParser()
    asked.add_argument("only", nargs="?", default="all", choices=[*ENGINES, "masked", "all"])
    asked.add_argument("--exe", type=Path, default=REPO_ROOT / "target" / "debug" / "ralphy.exe")
    asked.add_argument("--peer-exe", default="")
    asked.add_argument("--distro", default="Ubuntu-22.04")
    asked.add_argument("--masked", default="")
    given = asked.parse_args()
    if given.peer_exe and not given.peer_exe.startswith("/"):
        # Git Bash makes a Windows path of an argument that starts with `/home`.
        asked.error("--peer-exe is a path in Linux; in Git Bash, set MSYS_NO_PATHCONV=1")
    sys.exit(main(given))
