# The ADE shows the containers of each host

Status: proposed
Kind: structural
Protects: consistency of the ADE, security

Amends ADR-0036 (§2: a fifth effect class, **Engine**), ADR-0050 (an
**ephemeral console** is not a desk item) and ADR-0072 (D9: a local engine
socket).

Revised 2026-12-19 with the results of the spike of slice 0
([docs/research/containers-spike-0105.md](../research/containers-spike-0105.md)):
D2 to D5, D7, D13 to D15, "Not measured" and the options.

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
  machine also exposes `\\.\pipe\dockerDesktopWindowsEngine`. In Linux
  mode that pipe exists but answers HTTP 500: no engine is behind it.
- **Podman**, through its Docker-compatible API on a socket or a pipe. Its
  compatible API reports version 1.44 at most
  (`containers/podman` `version/version.go`); Podman 3.4.4 of Ubuntu 22.04
  reports 1.40.
- **WSL containers** (`wslc.exe`, WSL 2.9.3 or later, generally available
  since 2026-09-29). It runs Linux containers and has **no** Docker-compatible
  pipe on Windows. Its CLI gives JSON (`--format json`) for
  `container list`, `events`, `stats`, `image list`, `volume list`,
  `network list` and `inspect`. It has no `image history`. Inside the virtual
  machine of its session runs a Docker Engine (25.0.3, API 1.44), which
  `wslc system session run` reaches. It was measured with WSL 3.0.5. The operator wants to use it in place of Docker Desktop on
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
The `Wslc` backend reads the Docker Engine API of the engine inside the
`wslc` session through a tunnel: one long-lived
`wslc system session run docker system dial-stdio` process, whose standard
input and output carry HTTP/1.1 to the engine's socket. The backend is
the same `bollard` client as `DockerApi`, given a custom transport
(`connect_with_custom_transport`): a pooled `hyper-util` client whose
connector opens one tunnel for each connection. So it gets what the CLI
does not give (load as numbers, image history, the container diff, image
events) with no second client. A stream (events, a log follow) holds a
connection, so it has a tunnel of its own; the pool reuses the others, drops
an idle one after 90 s through a pool timer, and keeps at most 4 idle. A
tunnel that dies is replaced at the next call. When the tunnel cannot start (no `docker` in the session), the backend
works with the CLI alone and the view names what is missing. The read
paths were measured (spike B1, T5): a process for each call costs about
1 s of CPU per cycle with 30 containers; `bollard` through the tunnel costs
8 to 22 ms.
The engine kind (Docker Linux, Docker Windows containers, Podman, WSL
containers) is an attribute the engine reports. Both are Rust enums,
matched exhaustively. A new engine is a new variant, not a plug-in.

**D3. Every backend negotiates the API version before any other call,**
`ping` included. `bollard` 0.22 sends version 1.57 by default; Docker 28.1
refuses it with HTTP 400 even for `ping`, and answers at most 1.49. Podman
3.4 answers 1.40 and accepts a `ping` of a newer version, so the version
comes from `/version`, never from a ping that succeeded.

**D4. The `Wslc` backend runs `wslc` only with an argv,** never a shell
line, with a timeout and a cap on the output (D21). A `wslc` failure is
read from its exit code and its error code (`WSLC_E_*`, `ERROR_*`), never
from its text: the text follows the language of Windows. A tunnel ends when the backend closes
its pipes; none was left in the session in the spike. A process that
`session run` started and that the backend killed instead keeps running in
the session, so the backend closes a tunnel and does not kill it.

The crate runs no `docker` or `podman` program on the host for a read or an
operation: those engines are read through their API. The `docker` of the
tunnel runs inside the `wslc` session, as a fixed argv of `session run`. It builds a `docker`, `podman` or `wslc` argv only
for an **ephemeral console** (D15).

### Which engines a host has

**D5. Each daemon finds the engines of its own machine** when a page first
opens the view, never on the daemon's start path, and again when the view
opens and the last search is older than 60 s. It tries the endpoint of
`DOCKER_HOST` and of the current Docker context, the platform defaults, the
Docker Desktop pipes of both engines, the Podman sockets and pipes, and
`wslc` when it is on the `PATH`. `wslc` is read in the default session of
the operator's account, the one every process of the account shares, so
the containers an agent starts are in it. An endpoint that answers `/_ping` within
2 s is an engine. Two endpoints that report the same engine ID are one
engine (Podman can take the `docker_engine` pipe).

**D6. Only local endpoints are engines.** A `unix://` or `npipe://`
endpoint is used, and the `wslc` tunnel, which is a child process of the
daemon on the same machine. A `tcp://`, `ssh://` or any other endpoint (from
`DOCKER_HOST` or a context) is not called: it is shown as an engine state,
"not supported: not on this machine", with the endpoint. An engine on
another machine is reached through that machine's daemon (D8).

**D7. A failure to reach an engine is shown as a failure.** "No access" (a
user outside the `docker` or `docker-users` group), "engine stopped",
"the Podman socket is off" and the D6 state are states of the engine, each
with its reason. They are never an empty list (ADR-0070). A pipe that
answers HTTP 500 with an empty body is "engine stopped" (the Docker Desktop
pipe of the engine not in use). A pipe or socket that does not exist is
"not installed". A rootless Podman engine whose `/info` reports the
`cgroupfs` cgroup driver is "limited": its load is not shown, because its
stats do not describe the container, and its list is read again every 30 s
while the view is open, because its events may not arrive.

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
daemon of each host watches `/events` of each `DockerApi` engine and of
the engine inside each `wslc` session, through its own tunnel (D2), or
`wslc events --format json`
when the backend works with the CLI alone. The CLI reports no image event, so
then the image list is read again when the view opens and after each image
verb. It groups the events for
250 ms and pushes `containers.dirty`. After a stream reconnects, it reads the
whole list again, because events are lost while the stream is down. Peers do
not push to the page, so the page reads the list of a peer again every 30 s
while the view is open. With no page on the view, no daemon watches or reads
anything for it.

**D14. Load is sampled only while the view is visible.** Engine containers:
one sample every 5 s, at most 50 running containers per cycle, the CPU
percent computed by the daemon from two samples, because a one-shot sample
has no previous value. A `Wslc` engine is sampled the same way through its
tunnel. With the CLI alone it is sampled by one `wslc stats --all --format
json`, which gives text that is parsed and takes 2 s with 10 containers and
6 s with 30, so the next cycle starts 5 s after the last one ends.

The budget, while the view is visible, with 30 running containers: the
daemon spends at most 1 % of one core on load (spike B1 measured 0.2 %
through Docker Desktop's pipe and through a `wslc` tunnel). With no page on
the view it spends nothing. The engine's own work to compute the stats is
outside the budget and grows with the containers sampled (about 5 ms of CPU
per container per cycle in the `wslc` VM); the cap of 50 containers per
cycle bounds it. The
CPU of the machine is time spent, as `GetSystemTimes` counts it; it differs
from Task Manager's "Processor Utility" by a few points, and the view does
not claim to match it. The machine:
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

The shell does not end with its client: on Docker and on `wslc`, a killed
`exec -it` client leaves its shell running in the container, and the engine
API has no call to stop an exec process. So the shell is started with a
token in its environment (`exec -it -e RALPHY_SHELL=<token>`). When the
console ends, the daemon writes `exit` and an end of input to it, waits up
to 2 s, ends the client, and then runs one more `exec` with a fixed argv that
sends a hang-up to each process of the container whose environment holds
the token. The token is an argument of that argv, never text inside a
command line. When that `exec` fails (an image with no `sh`, a Windows
container), the console says that the shell may still run in the container.
`exec -it` asks the terminal for the cursor position before it starts the
shell; the ADE's terminal answers, so no change is needed there.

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
`wslc` CLI call has a timeout of 10 s and a cap of 4 MiB of output, and a
call through a tunnel has the timeout and the caps of a `DockerApi` call; the volume
size is read only by `volume.size`, because `/system/df` takes seconds.

**D22. The view is on when an engine is found,** and a switch in Settings
turns it off for that daemon. With it off, the routes of D9 answer "off"
and the verbs of D10 are refused.

## Slices

The decision is built in this order. Each slice ships on its own.

0. **Spike.** Done 2026-12-19, `wslc` first, because the operator wants it
   in place of Docker Desktop. Results:
   [docs/research/containers-spike-0105.md](../research/containers-spike-0105.md).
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
- **Read `wslc` through its CLI alone.** Rejected: its stats are text
  sampled over 2 s, it reports no image event, the labels in its list are
  one string that cannot be split, and it has no image history and no diff,
  so the origin view would lose the rebuilt Dockerfile on `wslc`. The CLI
  stays the fallback when the session's API cannot be read.
- **Reach the session's API with one `session run curl` per call, or one
  `session run sh` per cycle.** Rejected: a process for each call cost about
  1 s of CPU per cycle with 30 containers, and one script per cycle 55 ms,
  against 9 ms for the tunnel (spike B1).
- **Call the WSL containers API through its C projection** (FFI). Rejected
  for now: Windows only, `unsafe` code, and a young API. The tunnel gives the
  whole Docker Engine API with no `unsafe` code.
- **Exec through the API with an attached stream** for the shell. Rejected:
  it needs a hijacked stream and a resize protocol. The free console already
  does both for any argv.
- **Pull through the API.** Rejected: the API needs the registry
  credentials in a header, so the daemon would read the operator's
  credential store. The CLI already uses it.
- **Hide the secrets in the page.** Rejected: the values would already have
  crossed the peer link and reached the browser.
- **Apple container on macOS** (`apple/container`, macOS 26 on Apple
  silicon, one lightweight VM for each Linux container). Not in the slices
  now: no Mac is available to measure it. It has no Docker API of its own.
  Two later paths: the socktainer project serves a Docker-compatible API
  (1.51, partial) on `$HOME/.socktainer/container.sock`, which would be one
  more `unix://` endpoint of the `DockerApi` backend in the D5 search; and a
  native backend over the `container` CLI would be a new variant of the D2
  enum, after a spike on a Mac, as `wslc` had.
- **Depend on the `cherino` crate** (`celestia-island/cherino`, a Rust
  library with a Docker backend through `bollard` and `wslc` and Apple
  container backends through their CLIs). Rejected: its license (SySL-1.0)
  is not an open-source license that the repo accepts, it has no release,
  its `wslc` backend uses the CLI that the spike measured as the slow path,
  and it puts the backends behind a trait where D2 wants a closed enum.
- **A web container manager next to Ralphy** (Portainer, Dozzle, Arcane).
  Rejected: a second server, a second login and a second agent per host. The
  daemon of each host is already that agent.
- **The `sysinfo` crate for the load of the machine.** Rejected: a large tree
  for two numbers, and `ralphy-proc-util` already chose one call per
  platform.

## Not measured

The spike of slice 0 answered the rest. Still open:

- Windows containers on Docker Desktop: the stats fields, `exec -it` with
  `powershell` and `cmd`, and whether a published port answers on
  `127.0.0.1`. It needs Docker Desktop switched to Windows mode.
- Whether the engine inside the `wslc` session keeps its socket path, its
  `curl` and its API version across WSL updates. Microsoft does not document
  it; the CLI fallback of D2 covers a change.
- The first `wslc` call after the session's virtual machine stops.
- An endpoint whose engine is starting or does not answer.
- A current Podman release, and Podman with a systemd user session.
- Apple container on macOS 26, through socktainer and through its CLI.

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
- D14, the budget: not checked by code; measured again with the `bench`
  probe of the spike (docs/research/containers-spike-0105.md, B1) when the
  read path of a backend changes.
- D21: not checked by code: each limit is a named constant, reviewed in the
  PR.
- D3, D5, D7, D9, D11, D13, D14, D15, D16, D18, D19, D22: not checked by
  code: behavior, pinned by the tests of each slice.
- D8, D10: not checked by code: manual, reviewed in the PR (the verb half of
  ADR-0036 §1 has no check yet, docs/ARCHITECTURE.md §5).
