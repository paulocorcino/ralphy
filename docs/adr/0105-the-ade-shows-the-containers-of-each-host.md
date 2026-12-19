# The ADE shows the containers of each host

Status: proposed
Kind: structural
Protects: consistency of the ADE, security

Amends ADR-0036 (§2: a fifth effect class, **Engine**), ADR-0050 (an
**ephemeral console** is not a desk item) and ADR-0072 (D9: a local engine
socket).

## Context

The operator works on several machines through the ADE: this computer, a
WSL peer, and peers on other machines (ADR-0052, ADR-0067). Agents start,
build and change containers in their consoles. The operator has no view of
those containers in the ADE. To see them, the operator opens a console and
types engine commands, and a phone makes that slow.

The operator asked for a small, read-first view, close in function to
lazydocker: list the containers of every connected host, read their logs,
load, origin and network, and do the few operations a person does by hand
(start, stop, restart, shell, remove, pull). The agents do the rest.

Four container engines are in use on the operator's machines, measured on
2026-12-19:

- **Docker** with a Linux engine. Docker Desktop 4.x on Windows answers on
  `npipe:////./pipe/dockerDesktopLinuxEngine`; Docker CE on Linux on
  `/var/run/docker.sock`.
- **Docker with Windows containers.** Docker Desktop on the same Windows
  machine also exposes `\\.\pipe\dockerDesktopWindowsEngine` (both pipes
  were present at the same time).
- **Podman**, through its Docker-compatible API on a socket or a pipe. Its
  compatible API reports version 1.44 at most
  (`containers/podman` `version/version.go`).
- **WSL containers** (`wslc.exe`, WSL 2.9.3 or later, generally available
  since 2026-09-29). It runs Linux containers and has **no** Docker-compatible
  API: no pipe was found. Its CLI gives JSON (`--format json`) for
  `container list`, `events`, `stats`, `image list`, `volume list`,
  `network list` and `inspect`. It has no `image history`. It was measured
  with WSL 3.0.5. The operator wants to use it in place of Docker Desktop on
  Windows.

The Docker Engine API is a local HTTP API on a socket or a named pipe. It
gives everything the view needs: the lists, `/events` as a stream, logs as a
stream, one-shot stats, image history, the container diff, and archive reads.
The `bollard` crate (Apache-2.0, 0.22.0 of 2026-11-30, hyper 1 and tokio,
which the daemon already uses) is a maintained client for it. Its default
features reach a Unix socket and a Windows named pipe, read `DOCKER_HOST`
and the Docker contexts, and know the Podman sockets and states.

Access to an engine is root on that host, or administrator on Windows. The
ADE session can already open a console and run any engine command
(ADR-0072 D1), so the view gives the operator no new power. It does add a
new outside surface to the daemon, new verbs, and secrets on screen: the
environment of a container and the history of an image often hold
passwords.

The product needs one more fact that it does not read today: the load of
the machine (CPU and memory). The daemon has no reader for it
(`ralphy-proc-util` avoids the `sysinfo` crate on purpose,
`crates/ralphy-proc-util/Cargo.toml`).

## Decision

### Where the code lives

**D1. One crate owns the container engines: `ralphy-containers`.** It is a
leaf crate that may use `ralphy-proc-util` (program lookup, a spawn with a
timeout and an output cap, the child environment scrub of ADR-0072 D7), as
`ralphy-pricing` may use `ralphy-time`. It is the only crate that depends on
`bollard`, and the only crate that holds the names `docker`, `podman` and
`wslc` as programs to run. Code outside it uses the words of CONTEXT.md
(**container engine**, **engine container**, image, volume, network,
**compose project**). `ralphy-daemon` depends on it, as on `ralphy-telegram`.
It does not depend on `ralphy-core`.

**D2. The crate has two backends and one closed list of engine kinds.** A
backend is how the crate talks to an engine: `DockerApi(endpoint)` through
`bollard`, or `Wslc(program)` through the `wslc` CLI with `--format json`.
The engine kind (Docker Linux, Docker Windows containers, Podman, WSL
containers) is an attribute the engine reports. Both are Rust enums,
matched exhaustively. A new engine is a new variant, not a plug-in.

**D3. The `DockerApi` backend always negotiates the API version** with the
engine before the first call, because Podman answers at most 1.44 and
`bollard` targets a later version.

**D4. The `Wslc` backend runs `wslc` only with an argv,** never a shell
line, with a timeout and a cap on the output (D21). The crate runs no
`docker` or `podman` program for a read or an operation: those engines are
read through their API. It builds a `docker`, `podman` or `wslc` argv only
for an **ephemeral console** (D15).

### Which engines a host has

**D5. Each daemon finds the engines of its own machine** when a page first
opens the view, never on the daemon's start path, and again when the view
opens and the last search is older than 60 s. It tries the endpoint of
`DOCKER_HOST` and of the current Docker context, the platform defaults, the
Docker Desktop pipes of both engines, the Podman sockets and pipes, and
`wslc` when it is on the `PATH`. An endpoint that answers `/_ping` within
2 s is an engine. Two endpoints that report the same engine ID are one
engine (Podman can take the `docker_engine` pipe).

**D6. Only local endpoints are engines.** A `unix://` or `npipe://`
endpoint is used. A `tcp://`, `ssh://` or any other endpoint (from
`DOCKER_HOST` or a context) is not called: it is shown as an engine state,
"not supported: not on this machine", with the endpoint. An engine on
another machine is reached through that machine's daemon (D8).

**D7. A failure to reach an engine is shown as a failure.** "No access" (a
user outside the `docker` or `docker-users` group), "engine stopped",
"the Podman socket is off" and the D6 state are states of the engine, each
with its reason. They are never an empty list (ADR-0070).

### Hosts and peers

**D8. Each daemon answers only for its own machine, and is the only client
of its engines.** No engine socket is exposed on a network.

**D9. The read is a route, joined as `/api/sessions` is.** `GET
/api/containers` answers the engines and their engine containers, images,
volumes and networks of this daemon and of its peers; `?local=1` answers
this daemon only. The header `x-ralphy-unanswered` names the peers that did
not answer, and the view shows each one as "no answer", never as "no
containers". The detail reads (inspect, history, origin, diff) are routes
of the same family, sent to the daemon that hosts the engine.

**D10. The operations are verbs of a fifth effect class, Engine** (amends
ADR-0036 §2): a change to the objects of a container engine on the daemon's
own machine. The daemon makes it directly through `ralphy-containers`. No
repo is involved, no `ralphy` child is spawned, and the run lock does not
apply. The verbs are: `container.start`, `container.stop`,
`container.restart`, `container.remove`, `project.remove` (a **compose
project**), `image.remove`, and `volume.size` (a read that takes seconds).
The page sends a daemon, an engine, a kind of object and an ID. The daemon
checks the shape of each before it reaches the engine.

**D11. An Engine verb for a peer is relayed** on the peer link, through
`/api/peer/command`, as the registry verbs are (ADR-0036 amendment of
2026-09-30). The control is the peer's bearer token: a peer daemon is
trusted as much as the local daemon (ADR-0072, trust zones), and it can
already open a console on that machine. The peer serves the verb against its
own engines and never routes it again. The daemon that runs the operation
writes the audit line, with the device and the daemon that relayed it. The
relaying daemon writes no second line.

**D12. A console token and an MCP tool cannot call** the routes of D9 or
the verbs of D10. Only an operator session can.

### Reading and refresh

**D13. The view reads when it opens.** While a page has the view open, the
daemon of each host watches `/events` of each `DockerApi` engine and
`wslc events --format json` of each `Wslc` engine. It groups the events for
250 ms and pushes `containers.dirty`. After a stream reconnects, it reads the
whole list again, because events are lost while the stream is down. Peers do
not push to the page, so the page reads the list of a peer again every 30 s
while the view is open. With no page on the view, no daemon watches or reads
anything for it.

**D14. Load is sampled only while the view is visible.** Engine containers:
one sample every 5 s, at most 50 running containers per cycle, the CPU
percent computed by the daemon from two samples; one
`wslc stats --all --format json` per cycle for a `Wslc` engine. The machine:
one native call per platform, from a module of its own in `ralphy-proc-util`
(`GetSystemTimes` and `GlobalMemoryStatusEx` on Windows, `/proc/stat` and
`/proc/meminfo` on Linux, `host_statistics64` and `sysctl` on macOS). The
header of a host shows the machine's load, never the sum of its containers:
a Docker Desktop engine runs in a virtual machine whose limits are not the
machine's. The engine row shows the engine's own CPUs and memory from
`/info`. On a WSL peer, the machine is the WSL virtual machine, and the view
labels it so. The memory signal that ADR-0083 plans belongs in the same
module; it reads other system signals.

### Ephemeral consoles

**D15. The shell and the pull run in an ephemeral console.** It is a
**free console** that the desk does not keep (amends ADR-0050), that is not
started again after a daemon restart, and that is never suspended or
hibernated (ADR-0083): it is ended instead. It ends when the operator closes
its tab (the page sends the close), and when no page has attached to it for
15 minutes, so a phone in the background keeps its shell. It is in the
process registry like any console (ADR-0088). Its argv comes from
`ralphy-containers`: `docker -H <endpoint> exec -it <id> <shell>`, or the
`podman` or `wslc` form, with `bash` then `sh` on Linux and `powershell`
then `cmd` on Windows. The pull runs `<cli> pull <reference>`, so the
engine's CLI uses the operator's own registry logins; the daemon never reads
them. The reference is checked against the image reference grammar first.
When the engine's CLI is not on the `PATH`, the button is disabled and says
why.

### Removal

**D16. A removal shows the whole list before the operator confirms it.**
Named volumes are never selected by default. A network is offered only when
no other container uses it, and an image only when no other container uses
it. `project.remove` removes the containers and the networks that carry the
label of the compose project, so it works when the compose file is gone. An
image that a container uses cannot be removed: the view names the
containers, and offers no force.

### What the view shows

**D17. Secrets are removed by the daemon of the host, before it answers.**
The values of a container's environment, the values in the `ENV` and `ARG`
lines of an image history and of a rebuilt Dockerfile, and the values in a
rebuilt `run` command are replaced by a mark. No answer of D9 carries a raw
inspect document. To see the values of one container, the operator calls
`container.env`, a read of the Engine class; its audit line names the
container and holds no value. A shown value is not kept in the page's
storage and never goes to a log line. Logs are shown as the engine gives
them: a secret that a program prints in its log is not removed.

**D18. The origin of a container is read in this order:**

1. When the labels of the compose project or of the image build name a path
   inside a registered project of that host (the path is confined as a
   write path is, `confine.rs`), the view opens the real compose file and
   Dockerfile in the editor.
2. Otherwise it shows a **rebuilt Dockerfile** from the image history,
   marked as approximate. The lines whose source is lost (the source path of
   `COPY` and `ADD`, the build stages before the last one) are marked. WSL
   containers have no image history, and the view says so.
3. It also shows the `run` command rebuilt from the container, and the
   files the container changed since it started (the container diff).

**D19. A published port offers "Copy address" always, and "Open"** only when
the page's own address is a loopback name and the container is on the
daemon the page talks to: then "Open" opens `http://localhost:<port>`. A
page behind a tunnel has the tunnel's address, so it gets no "Open". When
ADR-0090 is built, "Open" calls its `port.preview` verb with the port the
view already knows; a port of a peer waits for the later decision that
ADR-0090 D12 names.

**D20. The load lines are drawn by the chart module of ADR-0106.**

### Limits and the switch

**D21. Every read and stream has a constant** (ADR-0072 D11): 2,000
containers per engine; log follow starts at the last 500 lines and a frame
holds at most 64 KiB; a history or a detail answer is cut at 1 MiB; a
`wslc` call has a timeout of 10 s and a cap of 4 MiB of output; the volume
size is read only by `volume.size`, because `/system/df` takes seconds.

**D22. The view is on when an engine is found,** and a switch in Settings
turns it off for that daemon. With it off, the routes of D9 answer "off"
and the verbs of D10 are refused.

## Slices

The decision is built in this order. Each slice ships on its own.

0. **Spike.** It answers "Not measured" below, `wslc` first, because the
   operator wants it in place of Docker Desktop.
1. **Docker API engines, local daemon:** discovery, the list, events, logs,
   start, stop and restart, the shell, and the machine load.
2. **WSL containers:** the `Wslc` backend, with what the spike found.
3. **Peers:** the joined read and the relayed verbs.
4. **Origin and the other lists:** images, volumes, networks, the rebuilt
   Dockerfile, the container diff, and `container.env`.
5. **Removal and pull:** D16 and the pull console.
6. **Charts and "Open":** the load lines (ADR-0106) and `port.preview` when
   ADR-0090 is built.

## Consequences

- ADR-0036 §2 gains a fifth class, **Engine**. Its division rule gains one
  case: a change to a container engine of the daemon's own machine is made
  by the daemon directly, through its one owner.
- ADR-0050 gains one exception: an ephemeral console is never a desk item.
- ADR-0072 D9 gains an amendment: a local engine socket is not an outside
  service on a network. It keeps a timeout, a cap and a checked shape,
  without HTTPS. ARCHITECTURE.md §9 gains the row "Container engine →
  daemon and ADE".
- `ralphy-proc-util` gains a feature of `windows-sys`
  (`Win32_System_SystemInformation`) and a module with `unsafe` FFI
  (ADR-0072 D13).
- The term "container" already names the console's process container of
  ADR-0088 (a job object or a cgroup). CONTEXT.md has **container engine**,
  **engine container** and **ephemeral console**. The UI says "container";
  code and docs say "engine container" where both meanings are near.
- The page and the CLI never call an engine. A second reader of the engines
  outside `ralphy-containers` is a defect.

## Considered options

- **Drive the `docker` and `podman` CLIs with `--format json` for
  everything.** Rejected: a spawn for each refresh and a long-lived
  `docker events` process; the two CLIs give different JSON, events
  included; the CLI must be on the `PATH`. lazydocker moved its log view from
  the binary to the SDK for the same reasons.
- **A port with adapter crates, as cloud storage has (ADR-0103).** Rejected:
  there is one consumer, the daemon, and the engines are a closed list. A
  port would add a layer with no second caller.
- **Call the WSL containers API through its C projection** (FFI). Rejected
  for now: Windows only, `unsafe` code, and a young API. The CLI gives the
  same facts with JSON.
- **Exec through the API with an attached stream** for the shell. Rejected:
  it needs a hijacked stream and a resize protocol. The free console already
  does both for any argv.
- **Pull through the API.** Rejected: the API needs the registry
  credentials in a header, so the daemon would read the operator's
  credential store. The CLI already uses it.
- **Hide the secrets in the page.** Rejected: the values would already have
  crossed the peer link and reached the browser.
- **A web container manager next to Ralphy** (Portainer, Dozzle, Arcane).
  Rejected: a second server, a second login and a second agent per host. The
  daemon of each host is already that agent.
- **The `sysinfo` crate for the load of the machine.** Rejected: a large tree
  for two numbers, and `ralphy-proc-util` already chose one call per
  platform.

## Not measured

The spike of slice 0 measures these:

- Which `wslc` session the daemon sees, and whether containers that an agent
  starts with `wslc run` in a console are in it.
- The shape of `wslc events --format json` and of `wslc stats --format json`.
- `bollard` against the Windows containers engine and against Podman on a
  Windows pipe.
- `docker exec -it` and `wslc exec -it` inside the ADE's ConPTY on Windows.
- Whether the process that `exec` started ends when its client ends. If the
  engine keeps it, the view says so when the shell closes.
- Whether a port published by a Windows container or by WSL containers
  answers on `127.0.0.1` of the host.
- The cost of one sample cycle with 30 running containers.
- The build cost of `bollard` and `bollard-stubs` (time and binary size).
- Whether Docker Desktop runs both engines at once, or only keeps both pipes.

## Compliance

- D1: to be checked by a new test in `crates/xtask/tests/crate_dependencies.rs`
  that reads the full `cargo metadata` graph, external crates included: no
  package but `ralphy-containers` depends on `bollard`, and
  `ralphy-containers` depends on no workspace crate but `ralphy-proc-util`.
  `core_and_adapters_keep_their_dependency_edges` cannot check this alone: it
  keeps only workspace packages.
- D2: checked by the compiler: exhaustive `match` on the backend and the
  engine kind.
- D4: to be checked by a new ratchet in `crates/xtask/tests/ratchets/`: the
  string literals `"docker"`, `"podman"`, `"wslc"` and `"wslc.exe"` occur in
  production code only under `crates/ralphy-containers/src`. The existing
  `spawn_sites_match_the_baseline` counts only `Command::new("<program>")`,
  so it cannot see an argv given to a console.
- D6: to be checked by a unit test of the endpoint filter in
  `ralphy-containers`: a `tcp://` or `ssh://` endpoint yields the
  "not supported" state and no call.
- D12: to be checked by a test in `crates/ralphy-daemon/src/tests/`: a
  console token is refused by each route of D9 and each verb of D10.
- D17: to be checked by a test in `ralphy-containers`: an inspect document
  and an image history with known values give answers that hold none of
  them; and by a daemon test: the audit line of `container.env` holds no
  value.
- D21: not checked by code: each limit is a named constant, reviewed in the
  PR.
- D3, D5, D7, D9, D11, D13, D14, D15, D16, D18, D19, D22: not checked by
  code: behavior, pinned by the tests of each slice.
- D8, D10: not checked by code: manual, reviewed in the PR (the verb half of
  ADR-0036 §1 has no check yet, docs/ARCHITECTURE.md §5).
