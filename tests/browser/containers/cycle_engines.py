"""The own program of each engine, and what `wb_containers_cycle.py` makes with it.

Every object has the label of the check and a name that starts with `ralphy-check-cycle-`, and
is removed only when it has both, or when its ID or name came from such an object.
"""

import json
import shutil
import socket
import subprocess
import tempfile
import time
from pathlib import Path

import cycle_scenarios as cycle
from wb_containers_1426 import LABEL, labels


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

    def inside(self):
        """The program that reads the engine: for WSL containers, the Docker of its session."""
        return ["wslc", "system", "session", "run", "docker"] if self.key == "wslc" else self.argv

    def facts_of_container(self, ref):
        return self.read("inspect", ref)

    def facts_of_image(self, ref):
        """The facts of an image as Docker gives them, or `None`."""
        found = self.read("image", "inspect", ref)
        if found and not found["Id"].startswith("sha256:"):
            found["Id"] = f"sha256:{found['Id']}"
        return found

    def read(self, *args):
        done = run([*self.inside(), *args])
        found = json.loads(done.stdout or "[]") if done.returncode == 0 else []
        return found[0] if found else None

    def build(self, name, base):
        """An image of the check: `base` with the label, so it has its own ID and one name."""
        recipe = f"FROM {base}\nLABEL {LABEL}\n"
        if self.key == "docker":
            done = subprocess.run(
                ["docker", "build", "-q", "-t", name, "-"], input=recipe,
                capture_output=True, encoding="utf-8", errors="replace",
            )
        elif self.key == "wslc":
            with tempfile.TemporaryDirectory(prefix="ralphy-check-build-") as folder:
                Path(folder, "Dockerfile").write_bytes(recipe.encode())
                done = run(["wslc", "build", "-t", name, folder])
        else:
            script = (
                'd=$(mktemp -d /tmp/ralphy-check-build-XXXXXX) && printf "FROM %s\\nLABEL %s\\n" "$0" "$1" '
                '> "$d/Dockerfile" && podman build -q -t "$2" "$d"; r=$?; rm -rf "$d"; exit $r'
            )
            done = run([*self.linux, "bash", "-c", script, base, LABEL, name])
        if done.returncode != 0:
            raise RuntimeError(f"{self.key} build ended with {done.returncode}: {done.stderr.strip()[-300:]}")

    def inspect(self, ref, *kind):
        """The facts of an object, or `None` when it is not there."""
        done = run([*self.argv, *kind, "inspect", ref])
        found = json.loads(done.stdout or "[]") if done.returncode == 0 else []
        return found[0] if found else None

    def processes(self, container):
        """The command lines in the container; a `Z` is dead, and `sleep 1` comes and goes."""
        # `wslc exec` refuses a container that it does not know as running, so the engine is asked.
        done = run([*self.inside(), "exec", container, "ps", "-o", "stat,args"], check=True)
        rows = [line.split(None, 1) for line in done.stdout.splitlines()[1:]]
        short = ("ps -o stat,args", "sleep 1", "sleep 2")
        return [args.strip() for stat, args in rows if stat[0] != "Z" and args.strip() not in short]

    def usable(self, container):
        """Whether the own program of the engine runs something in the container."""
        return run([*self.argv, "exec", container, "true"]).returncode == 0

    def recover(self, container):
        """Stops the container in its engine and starts it with the engine's own program."""
        run([*self.inside(), "stop", container])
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
        self.image_name = f"{self.prefix}-image:1"
        # The anonymous volume of the check container, and the image that the page pulls.
        self.anonymous, self.borrowed = None, None
        # What a run that was killed left.
        for part in ("", "-neighbor", "-port", "-ends", "-rm", "-page", "-apart", "-project-api", "-project-db"):
            self.remove_one("container", f"{self.prefix}{part}")
        self.remove_image()
        for net in ("-net", "-project-net", "-apart-net"):
            self.remove_one("network", f"{self.prefix}{net}")
        for volume in ("-data", "-kept", "-kept_backup", "-project-data", "-apart-data"):
            self.remove_one("volume", f"{self.prefix}{volume}")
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

    def create(self, name, options, command, verb=("create",), image=None):
        ident = self.engine.run(*verb, "--name", name, *labels(), *options, image or self.image, *command)
        self.made.append(("container", ident.splitlines()[-1]))

    def build(self):
        self.engine.build(self.image_name, self.image)
        return self.image_name

    def volume(self, name, *more):
        options = [part for label in more for part in ("--label", label)]
        self.engine.run("volume", "create", *labels(), *options, name)
        self.made.append(("volume", name))

    def network(self, name, *more):
        options = [part for label in more for part in ("--label", label)]
        made = self.engine.run("network", "create", *labels(), *options, name)
        self.made.append(("network", name))
        return made

    def lists(self):
        """The IDs or names of each list of the engine."""
        asked = {
            "containers": ("ps", "-a", "-q", "--no-trunc"),
            "images": ("images", "-q", "--no-trunc"),
            "volumes": ("volume", "ls", "-q"),
            "networks": ("network", "ls", "--format", "{{.Name}}"),
        }
        found = {}
        for kind, args in asked.items():
            done = run([*self.engine.inside(), *args])
            if done.returncode != 0:
                raise RuntimeError(f"the list of {kind} ended with {done.returncode}")
            found[kind] = set(done.stdout.split())
        found["images"] = {i if i.startswith("sha256:") else f"sha256:{i}" for i in found["images"]}
        return found

    def remove_image(self):
        facts = self.engine.facts_of_image(self.image_name)
        if facts is None:
            return
        key, value = LABEL.split("=")
        tags = [tag.removeprefix("localhost/") for tag in facts["RepoTags"]]
        if tags != [self.image_name] or (facts["Config"].get("Labels") or {}).get(key) != value:
            raise RuntimeError(f"image {self.image_name} is not of this check: it stays")
        self.engine.run("rmi", self.image_name)

    def ground(self):
        """The network, the volume and the neighbor."""
        net, volume = f"{self.prefix}-net", f"{self.prefix}-data"
        made = self.network(net)
        if self.engine.key == "podman":
            # Podman 3.4.4 of Ubuntu 22.04 writes version 1.0.0, which its plugins refuse.
            run([*self.engine.linux, "sed", "-i", "s/\"cniVersion\": \"1.0.0\"/\"cniVersion\": \"0.4.0\"/", made])
        self.volume(volume)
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
        # The containers first: they use the image, the volume and the network.
        for kind, ref in sorted(self.made, key=lambda one: one[0]):
            self.remove_one(kind, ref)
        self.remove_image()
        # Its name came from the check container, so it is of the check.
        if self.anonymous and self.anonymous in self.lists()["volumes"]:
            self.engine.run("volume", "rm", self.anonymous)
        if self.borrowed and self.engine.facts_of_image(self.borrowed):
            self.engine.run("rmi", self.borrowed)
        self.borrowed = None
        if self.pulled:
            run([*self.engine.argv, "rmi", self.image])
            self.pulled = False

    def left(self):
        return [ref for kind, ref in self.made if self.facts(kind, ref) is not None]
