"""The scenarios of the Stats, Origin and Network tabs, for `wb_containers_1426.py`.

Scenario p  Stats shows the tiles and the last five minutes, and each row draws a line
Scenario q  Origin opens the compose file of a project of the scratch daemon
Scenario r  a container with no source shows what was rebuilt
Scenario s  Network shows the published port, the network and its neighbor
Scenario t  "Show values" shows a marker, which goes when the container changes, and is
            in no file of the store of the daemon
Then the same tabs on a phone.

Every object has the label of the check and a name that starts with `ralphy-check-`, and is
removed by its ID.
"""

import shutil
import subprocess
import tempfile
from pathlib import Path

MARKER = "marker-value-1426-9f3c"
REPO = "ralphy-check/shop"
NET = "ralphy-check-net"
VOLUME = "ralphy-check-data"
ORIGIN = "ralphy-check-origin"
PEER = "ralphy-check-neighbor"
PLAIN = "ralphy-check-reporter"
BUILT = "ralphy-check-built:1426"
LAYERS = "ralphy-check-layers:1426"
BUSY = "while :; do i=0; while [ $i -lt 900 ]; do i=$((i+1)); done; sleep 0.05; done"
LOAD = f"""
dd if=/dev/zero of=/tmp/block bs=1M count=8 2>/dev/null
wget -q -O /dev/null http://{PEER}:80/ 2>/dev/null
{BUSY}
"""


def make_project(store):
    """A project of the scratch daemon, with a compose file and a Dockerfile."""
    root = Path(tempfile.mkdtemp(prefix="wb1426_shop_"))
    (root / "api").mkdir()
    (root / "compose.yaml").write_text("services:\n  api:\n    build: ./api\n", encoding="utf-8")
    (root / "api" / "Dockerfile").write_text("FROM alpine:latest\nRUN echo shop\n", encoding="utf-8")
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    registry = f'[repos."{REPO}"]\npath = \'{root}\'\n'
    (Path(store) / "repos.toml").write_text(registry, encoding="utf-8")
    return root


def make_layers():
    """A build context outside every project, for an image whose source is not found."""
    root = Path(tempfile.mkdtemp(prefix="wb1426_layers_"))
    (root / "requirements.txt").write_text("nothing\n", encoding="utf-8")
    lines = [
        "FROM alpine:latest",
        "ENV PYTHONUNBUFFERED=1",
        "ARG BUILD_MODE=check",
        "WORKDIR /srv",
        "COPY requirements.txt /srv/requirements.txt",
        "RUN echo installed > /srv/installed.txt",
        "EXPOSE 8000",
        'CMD ["sleep", "600"]',
    ]
    (root / "Dockerfile").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return root


class Objects:
    """What the scenarios make: each is removed by its ID."""

    def __init__(self, docker, labels, image):
        self.docker, self.labels, self.image = docker, labels, image
        self.containers, self.images, self.networks, self.volumes, self.folders = [], [], [], [], []

    def run(self, name, *args):
        self.containers.append(self.docker("run", "-d", "--name", name, *self.labels(), *args))
        return self.containers[-1]

    def build(self, tag, folder, *extra):
        context = self.labels(*extra)
        self.images.append(self.docker("build", "-q", "-t", tag, *context, str(folder)))

    def make(self, store):
        project = make_project(store)
        layers = make_layers()
        self.folders += [project, layers]
        self.networks.append(self.docker("network", "create", *self.labels(), NET))
        self.volumes.append(self.docker("volume", "create", *self.labels(), VOLUME))
        self.build(BUILT, project / "api", "com.docker.compose.service=api")
        self.build(LAYERS, layers)
        self.run(PEER, "--network", NET, "--network-alias", "web", self.image, "sleep", "900")
        compose = [
            "com.docker.compose.project=ralphy-check-shop",
            "com.docker.compose.service=api",
            f"com.docker.compose.project.working_dir={project}",
            f"com.docker.compose.project.config_files={project / 'compose.yaml'}",
        ]
        self.containers.append(
            self.docker(
                "run", "-d", "--name", ORIGIN, *self.labels(*compose),
                "--network", NET, "--network-alias", "api", "-p", "127.0.0.1::8080",
                "-e", f"API_TOKEN={MARKER}", "--memory", "256m", BUILT, "sh", "-c", LOAD,
            )
        )
        plain = self.run(PLAIN, "-v", f"{VOLUME}:/srv/data", "-p", "127.0.0.1::8000", LAYERS)
        self.docker("exec", plain, "sh", "-c", "echo x > /srv/report.txt; rm /srv/installed.txt")

    def remove(self):
        for args in (
            *[("rm", "-f", one) for one in self.containers],
            *[("rmi", "-f", one) for one in self.images],
            *[("network", "rm", one) for one in self.networks],
            *[("volume", "rm", one) for one in self.volumes],
        ):
            subprocess.run(["docker", *args], capture_output=True, check=False)
        for folder in self.folders:
            shutil.rmtree(folder, ignore_errors=True)


def pick(page, name):
    """Select the container `name`; on a phone, go back to the list first."""
    close = page.locator(".containers-detail .containers-detail-close")
    if page.viewport_size["width"] < 700 and close.is_visible():
        close.click()
    page.locator(f".container-row:has(.container-name:text-is('{name}'))").first.click()
    page.locator(".containers-detail-state").first.wait_for(state="visible", timeout=10000)


def tab(page, name):
    page.locator(f".containers-tab-{name}").click()


def shot(page, shots, name):
    page.screenshot(path=str(shots / f"{name}.png"))


def no_wider(page, check, what):
    """Nothing of the pane is cut at its right side."""
    wide = page.evaluate(
        """() => {
          const pane = document.querySelector(".containers-detail");
          const edge = pane.getBoundingClientRect().right;
          const cut = [...pane.querySelectorAll("*")].filter((one) => {
            const box = one.getBoundingClientRect();
            // A block that scrolls holds what is wider than it.
            const scrolls = ".containers-load-chart, .containers-code, .containers-network table, .containers-env,"
              + ".containers-layers, .containers-changed, .containers-sideways";
            return box.width > 0 && box.right > edge + 1 && !one.parentElement.closest(scrolls);
          }).map((one) => one.className || one.tagName);
          return [pane.scrollWidth - pane.clientWidth, cut.slice(0, 5)];
        }"""
    )
    check(f"{what} nothing is wider than the pane", wide[0] <= 0 and not wide[1], str(wide))


def scenario_stats(page, check, shots, prefix):
    pick(page, ORIGIN)
    tab(page, "stats")
    page.locator(".containers-tile").first.wait_for(state="visible", timeout=20000)
    # Some samples, so that the lines have a shape.
    page.wait_for_timeout(32000)
    tiles = page.locator(".containers-tile").all_inner_texts()
    check(f"p {prefix}there are five tiles", len(tiles) == 5, str(tiles))
    check(f"p {prefix}network and disk show rates", "/s" in tiles[2] and "/s" in tiles[3], str(tiles))
    check(f"p {prefix}the memory has its limit", "Limit 256 MB" in tiles[1], tiles[1])
    chart = page.locator(".containers-load-chart canvas")
    check(f"p {prefix}the chart is drawn", chart.count() == 1 and chart.is_visible())
    check(f"p {prefix}the CPU tile has its line", page.locator(".containers-tile-spark canvas").count() == 1)
    rhythm = page.locator(".containers-stats-rhythm").inner_text()
    check(f"p {prefix}it says how often", rhythm == "Every 5 s while this view is open.", rhythm)
    no_wider(page, check, f"p {prefix}")
    shot(page, shots, f"{prefix}stats")
    page.locator(".containers-load-card").scroll_into_view_if_needed()
    shot(page, shots, f"{prefix}stats-chart")


def scenario_rows(page, check, shots):
    row = page.locator(f".container-row:has(.container-name:text-is('{ORIGIN}'))").first
    row.scroll_into_view_if_needed()
    line = row.locator(".container-cpu-spark canvas")
    line.wait_for(state="attached", timeout=15000)
    painted = line.evaluate(
        """(c) => {
          const data = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
          let painted = 0;
          for (let i = 3; i < data.length; i += 4) if (data[i] > 0) painted += 1;
          return [c.width, c.height, c.getBoundingClientRect().width, painted];
        }"""
    )
    # A container that is almost idle has its line too: it is not cut at the edge.
    check("p a running row draws its CPU", painted[3] > 0 and painted[2] > 20, str(painted))
    row.screenshot(path=str(shots / "row-spark.png"))
    page.locator(".containers-list").screenshot(path=str(shots / "rows.png"))
    pick(page, PEER)
    tab(page, "stats")
    page.locator(".containers-tile").first.wait_for(state="visible", timeout=20000)
    check("p another container has its own tiles", page.locator(".containers-tile").count() == 5)


def scenario_origin(page, check, shots, prefix):
    pick(page, ORIGIN)
    tab(page, "origin")
    page.locator(".containers-compose").wait_for(state="visible", timeout=30000)
    card = page.locator(".containers-compose").inner_text()
    check(f"q {prefix}the compose card names the project", "compose.yaml" in card and REPO in card, card)
    body = page.locator(".containers-origin").inner_text()
    check(f"q {prefix}the run command has no value", MARKER not in body and "API_TOKEN=" in body)
    no_wider(page, check, f"q {prefix}")
    shot(page, shots, f"{prefix}origin")
    page.locator(".containers-run").scroll_into_view_if_needed()
    shot(page, shots, f"{prefix}origin-run")


def scenario_open_file(page, check, shots):
    page.locator(".containers-open-compose").scroll_into_view_if_needed()
    page.locator(".containers-open-compose").click()
    opened = page.locator(".tab.active", has_text="compose.yaml")
    opened.wait_for(state="visible", timeout=10000)
    check("q Open compose opens the file", opened.is_visible())
    page.get_by_text("build: ./api").first.wait_for(state="visible", timeout=15000)
    shot(page, shots, "origin-compose-file")
    opened.locator(".tab-close").click()
    page.locator('.rail button[title="Containers"]').click()


def scenario_rebuilt(page, check, shots, prefix):
    pick(page, PLAIN)
    tab(page, "origin")
    page.locator(".containers-rebuilt").wait_for(state="visible", timeout=30000)
    check(f"r {prefix}it says that no source was found", page.locator(".containers-no-source").is_visible())
    lines = page.locator(".containers-rebuilt-lines").inner_text()
    check(f"r {prefix}the lines are rebuilt", "WORKDIR /srv" in lines and "EXPOSE" in lines, lines)
    check(f"r {prefix}lost lines are marked", page.locator(".containers-rebuilt-lines .containers-lost").count() > 0)
    changes = page.locator(".containers-changes").inner_text()
    check(f"r {prefix}the changed files are listed", "/srv/report.txt" in changes, changes)
    no_wider(page, check, f"r {prefix}")
    shot(page, shots, f"{prefix}origin-rebuilt")
    page.locator(".containers-changes").scroll_into_view_if_needed()
    shot(page, shots, f"{prefix}origin-changes")


def scenario_network(page, check, shots, prefix):
    pick(page, ORIGIN)
    tab(page, "network")
    page.locator(".containers-nets").wait_for(state="visible", timeout=30000)
    body = page.locator(".containers-network").inner_text()
    check(f"s {prefix}the published port is shown", "127.0.0.1:" in body and "8080" in body, body)
    check(f"s {prefix}the network and its neighbor", NET in body and PEER in body, body)
    no_wider(page, check, f"s {prefix}")
    shot(page, shots, f"{prefix}network")


def holds_marker(folder):
    """The files under `folder` that hold the marker, or that could not be read."""
    found = []
    for path in Path(folder).rglob("*"):
        if not path.is_file():
            continue
        try:
            held = MARKER.encode() in path.read_bytes()
        except PermissionError:
            # A lock file is held by the daemon; it holds no text.
            held = path.suffix != ".lock"
        if held:
            found.append(path.name)
    return found


def check_values_sideways(page, check, what):
    """A long value stays in one line, and its block scrolls and not the pane."""
    blocks, lines = page.evaluate(
        """() => {
          const blocks = [...document.querySelectorAll(".containers-env")].filter((one) => one.clientWidth > 0);
          const values = [...document.querySelectorAll(".containers-overview :is(.containers-env dd, dd.containers-sideways)")]
            .filter((one) => one.clientWidth > 0);
          const lineHigh = (one) => parseFloat(getComputedStyle(one).lineHeight) || parseFloat(getComputedStyle(one).fontSize) * 1.6;
          const rows = (one) => one.innerText.trim().split("\\n").length;
          return [
            blocks.map((one) => one.scrollWidth > one.clientWidth),
            values.filter((one) => one.clientHeight > lineHigh(one) * (rows(one) + 0.6)).map((one) => one.textContent),
          ];
        }"""
    )
    check(f"t {what}no value wraps", not lines, str(lines))
    check(f"t {what}a block with a long value scrolls sideways", any(blocks), str(blocks))
    no_wider(page, check, f"t {what}")


def scenario_values(page, check, shots, store, prefix):
    pick(page, ORIGIN)
    tab(page, "network")
    page.locator(".containers-detail-tabs .seg-btn", has_text="Overview").click()
    pane = page.locator(".containers-detail")
    env = page.locator(".containers-env-value")
    check(f"t {prefix}the value is masked", MARKER not in page.content())
    page.locator(".containers-show-values").click()
    page.locator(".containers-hide-values").wait_for(state="visible", timeout=15000)
    check(f"t {prefix}Show values shows it", MARKER in env.all_inner_texts(), str(env.all_inner_texts()))
    page.locator(".containers-env").first.scroll_into_view_if_needed()
    shot(page, shots, f"{prefix}show-values")
    check_values_sideways(page, check, prefix)
    pick(page, PEER)
    check(f"t {prefix}it goes with another container", MARKER not in pane.inner_text() and MARKER not in page.content())
    pick(page, ORIGIN)
    check(f"t {prefix}and is masked again", MARKER not in page.content())
    held = holds_marker(store)
    check(f"t {prefix}no file of the daemon holds it", not held, str(held))


def run(page, check, shots, store, prefix=""):
    scenario_stats(page, check, shots, prefix)
    if not prefix:
        scenario_rows(page, check, shots)
    scenario_origin(page, check, shots, prefix)
    if not prefix:
        scenario_open_file(page, check, shots)
    scenario_rebuilt(page, check, shots, prefix)
    scenario_network(page, check, shots, prefix)
    scenario_values(page, check, shots, store, prefix)
    if not prefix:
        # The daemon wrote its log and its audit line by now.
        files = sorted(path.name for path in Path(store).iterdir())
        check("t the log and the audit log were searched", {"daemon.log", "daemon-audit.jsonl"} <= set(files), str(files))


def run_wslc(page, check, shots):
    pick(page, "ralphy-check-wsl")
    tab(page, "stats")
    page.locator(".containers-tile").first.wait_for(state="visible", timeout=20000)
    page.wait_for_timeout(11000)
    tiles = page.locator(".containers-tile").all_inner_texts()
    check("p wslc: there are five tiles", len(tiles) == 5, str(tiles))
    shot(page, shots, "stats-wslc")
    tab(page, "origin")
    page.locator(".containers-run").wait_for(state="visible", timeout=30000)
    shot(page, shots, "origin-wslc")
    tab(page, "network")
    page.locator(".containers-nets").wait_for(state="visible", timeout=30000)
    shot(page, shots, "network-wslc")
