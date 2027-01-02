# The ADE shows the containers of each host

Status: proposed
Kind: structural
Protects: consistency of the ADE, security

Amended by ADR-0107 (proposed: D14's machine part moves to
`ralphy-machine`, is read always and shown through the `machine` channel;
D13's peer subscription is the shared one of ADR-0107 D11; the Containers
module answers which container publishes a port).

Amends ADR-0036 (§2: a fifth effect class, **Engine**), ADR-0050 (an
**ephemeral console** is not a desk item) and ADR-0072 (D9: a local engine
socket).

Revised 2026-12-19 with the results of the spike of slice 0
([docs/research/containers-spike-0105.md](../research/containers-spike-0105.md)):
D2 to D5, D7, D13 to D15, "Not measured" and the options. Revised again
2026-12-20 after a second review: Engine verb names, the transport enum,
no `wslc` CLI reader, local pipes only, streams to the page, D17 as a list
of fields that may be shown, the test fake (D23) and the slice order.
Revised again 2026-12-26 with the measurements T6, T7 and D8: D1, D4, D15
and "Not measured"; and with the ID of a Podman engine: D5.
Revised again 2026-12-27: D15 (a cleanup that fails is tried again, and its
tries end), D21 (the log lines that the page keeps, and the time of a stop),
D5 (a search with a failure that can pass), D10 (the stop time of a restart),
and, as a decision of the operator, D17 (the text of an error); and after a
second review: D5 (the time that grows), D10 (the usual stop time), D15 (a
container with no shell) and D21 (a log that is followed again); and after the
review of the peers: D9 (a peer that gave no list), D11 (what counts as not
sent) and D13 (a peer that is read again); and with the origin of a container:
D17 (build arguments, the reveal on a peer, the network facts) and D18 (the
Dockerfile, for which there is no label); and with a container made with `--rm`:
D10 (what a restart refuses, the time of its start, and the stop of the daemon),
D4 (the end of `wslc start`), D17 (a later commit) and D19 (a port that Windows
chose). Revised 2026-12-28 with the measurements of a removal (part G of the
spike): D4, D10, D15, D16 and D21; and after a review of the removal (G8 to G11
of the spike): D10, D16 and D21; and, as a decision of the operator, D16 (a volume on
Podman whose name is the start of another one is offered). Revised 2026-12-29:
D21 (the sizes of the volumes come by themselves, and how a log is drawn).
Revised 2027-01-02, as a decision of the operator: D10, D16 and D21 (the daemon owns a
removal of containers).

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
leaf crate that may use `ralphy-proc-util` (program lookup, `no_window`,
`kill_tree`), as `ralphy-pricing` may use `ralphy-time`. It is the only
crate that depends on `bollard`, and the only crate that runs `docker`,
`podman` or `wslc` to reach an engine. (`ralphy-core`'s environment probe
names `docker` only to report the installed version; that is not engine
access.) Code outside it uses the words of CONTEXT.md (**container
engine**, **engine container**, image, volume, network, **compose
project**). `ralphy-daemon` depends on it, as on `ralphy-telegram`. It does
not depend on `ralphy-core`.

A child that the crate starts begins with no secret in its environment,
because the daemon removes its boot secrets from its own environment at
start (ADR-0072 D7, `take_boot_secrets`). A child that ends by itself runs
through `output_within` of `ralphy-proc-util`, which has a timeout and an
output cap, and every child of the crate gets `no_window`. `bollard` is
pinned to an exact version (`=`), because it is 0.x and its `bollard-stubs`
is a pre-release.

**D2. The crate has one API client, two transports and one closed list of
engine kinds.** The crate reads every engine through the Docker Engine API
with one `bollard` client. The transport is a Rust enum, matched
exhaustively:

- `Socket(endpoint)`: a `unix://` socket or a local `npipe://` pipe (D6).
- `EngineTunnel(program)`: `bollard`'s custom transport
  (`connect_with_custom_transport`) over a pooled `hyper-util` client whose
  connector starts one **engine tunnel** for each connection. An engine
  tunnel is one `wslc system session run env RALPHY_ENGINE_TUNNEL=<daemon id>
  docker system dial-stdio` process; its standard input and output carry HTTP/1.1 to the
  socket of the engine inside the `wslc` session. A stream (events, a log
  follow) holds a connection, so it has a tunnel of its own; the pool reuses
  the others. A tunnel that dies is replaced at the next call (spike T3).

A new engine tunnel is healthy when the version negotiation and a `ping` answer
within 5 s. When no healthy engine tunnel can be made, the engine has the D7 state
"engine API not reachable", with the reason. There is no second reader
through the `wslc` CLI: the spike never saw an engine tunnel fail, and the CLI
cannot give the view's facts (D7 and "Considered options"). The engine kind
(Docker Linux, Docker Windows containers, Podman, WSL containers) is an
attribute the engine reports, a second enum. A new engine is a new variant,
not a plug-in.

The read paths were measured (spike B1, T5), as CPU of the daemon per load
sample with 30 containers: a process for each call, about 1,000 ms; `bollard`
through an engine tunnel, 8 to 22 ms.

**D3. Every transport negotiates the API version before any other call,**
`ping` included. `bollard` 0.22 sends version 1.57 by default; Docker 28.1
refuses it with HTTP 400 even for `ping`, and answers at most 1.49. Podman
3.4 answers 1.40 and accepts a `ping` of a newer version, so the version
comes from `/version`, never from a ping that succeeded.

**D4. The crate runs `wslc` only as a fixed argv,** never a shell line: the
engine tunnel of D2, the ephemeral console of D15 and the start of a WSL
container (D10). A failure of `wslc` is read from the exit code and the error code of `wslc` (`WSLC_E_*`,
`ERROR_*`), never from its text: the text follows the language of Windows.
Its `--version` is read too, once for each search *(amendment of 2026-12-28)*: the
engine in the session gives only its own version, and D17 may show both.
A tunnel ends when the backend closes its pipes; none was left in the
session in the spike. A process that `session run` started and that the
backend killed instead keeps running in the session (spike W6, W9), so the
backend closes a tunnel and does not kill it. A tunnel program that still runs
30 s after its pipes are closed is killed through its own process handle. A
daemon that was killed left
no tunnel when this was measured (T6). As a second protection, the first
time a page opens the view after a daemon start, the daemon ends each
process in the session whose environment holds `RALPHY_ENGINE_TUNNEL` with
another marker ID. The marker ID is new at each daemon start: an ID that
stays the same would keep the tunnels of the dead daemon. The sweep can end
a tunnel of a second live daemon of the same account; that daemon opens a
new one at its next call.

*Amendment of 2026-12-27: a WSL container is started by `wslc start <full ID>`.*
A service of Windows holds the ports of Windows and serves `wslc exec`. It sees
that a container stopped, also when the engine API stopped it, but it does not
see a start by the API: the container then runs with a dead port, `wslc exec`
refuses it, `wslc stop` ends well and stops nothing, and `wslc start` fails with
`E_FAIL` (measured with 3.0.5, docs/research/containers-spike-0105.md, part F).
The daemon passes only an ID of 64 hex digits, gives the program the time that
is left of the operation, at most 20 s, and then ends it; the program also ends
with the operation when the daemon stops (D10). It reads the exit code
and the error code: `WSAEADDRINUSE` is a port in use, and
`WSLC_E_CONTAINER_NOT_FOUND` a container that is gone. The output is only in
`engine_text` (D17).

*Amendment of 2026-12-28: a WSL network and a WSL volume are removed by `wslc`.*
After a removal by the API, the service of Windows keeps the name of a network in
use until the session VM starts again, and it keeps the file of a `vhd` volume
(part G). So the daemon runs `wslc network remove <full ID>` and
`wslc volume remove <name>`. A name that is not `[a-zA-Z0-9][a-zA-Z0-9_.-]*` is
never given to the program, and that volume is kept. The program does not know a
network that the API made, and ends with no error code: only then the API removes
it. Containers and images are removed by the API.

The crate runs no `docker` or `podman` program on the host to read or to
change an engine; it builds a `docker`, `podman` or `wslc` argv on the host
only for an **ephemeral console** (D15).

### Which engines a host has

**D5. Each daemon finds the engines of its own machine** when a page first
opens the view, never on the daemon's start path, and again when the view
opens and the last search is older than 60 s. When an engine did not answer in
time, refused the request or gave no connection, that search is old after 5 s,
because a busy engine answers again soon. While the same engine fails again in
the same way, the time grows: 5, 10, 20, 40, then 60 s, so an engine that
always fails does not cost a full search every 5 s. An engine that answers, or
a Refresh of the page, starts it again at 5 s. An engine that is stopped or not installed stays at 60 s, and an engine
that the daemon follows for an open page is asked by its own reader, not by a
new search. The Refresh button asks for a
new search whatever the age of the last one (`fresh=1`), and shares a search
that already runs. While a page shows the view, the daemon also searches again
when the last search is older than 60 s, so an engine that starts is shown
within about a minute. It tries, in parallel, the
endpoint of `DOCKER_HOST` and of the current Docker context, the platform
defaults, the Docker Desktop pipes of both engines, the Podman sockets and
pipes, and an engine tunnel when `wslc` is on the `PATH`. `wslc` is read in
the default session of the operator's account, the one every process of the
account shares, so the containers an agent starts are in it. An endpoint
that negotiates and answers `ping` within 2 s is an engine, and the whole
search ends within 3 s. Two endpoints that report the same engine ID are one
engine (Podman can take the `docker_engine` pipe). Podman makes a new
`info.ID` for each call (measured on 3.4.4), so the ID of a Podman engine is a
hash of its `Name` and its `DockerRootDir`, which stay the same. An engine
kind that no spike measured (Windows containers, Docker Desktop on macOS) is
labeled "experimental" until one does.

**D6. Only local endpoints are engines.** A `unix://` socket, a pipe of
this machine (`npipe:////./pipe/<name>`), and the engine tunnel are used. A
pipe path with a server name reaches another machine over SMB, so it is
refused. A `tcp://`, `ssh://` or any other endpoint (from `DOCKER_HOST` or
a context) is not called: it is shown as an engine state, "not supported:
not a local socket or pipe", with the endpoint. An engine on another machine is
reached through that machine's daemon (D8).

**D7. A failure to reach an engine is shown as a failure.** "No access" (a
user outside the `docker` or `docker-users` group), "engine stopped",
"the Podman socket is off", "engine API not reachable" (D2) and the D6
state are states of the engine, each with its reason. They are never an
empty list (ADR-0070). A pipe that answers HTTP 500 with an empty body is
"engine stopped" (the Docker Desktop pipe of the engine not in use). A pipe
or socket that does not exist is "not installed"; when a search did reach an
engine there and it is now gone, the engine is "engine stopped". While a page
shows the view, a later search does not take away an engine that the daemon
reached: the engine keeps its version and its state, and a read gives the last
failure at once, without a call to it, until the engine answers again. A rootless Podman engine
whose `/info` reports the `cgroupfs` cgroup driver is "limited": its load is
not shown, because its stats do not describe the container, and its list is
read again every 30 s while the view is open, because its events may not
arrive.

### Hosts and peers

**D8. Each daemon answers only for its own machine, and is the only client
of its engines.** No engine socket is exposed on a network.

**D9. The read is a route, joined as `/api/sessions` is.** `GET
/api/containers` answers the engines and their engine containers, images,
volumes and networks of this daemon and of its peers; `?local=1` answers
this daemon only. The header `x-ralphy-unanswered` names the peers that did
not answer, and the view shows each one as "no answer", never as "no
containers". A peer that answered without a list is not in that header and has
a state of its own: it is older and needs the update, it is newer and this
daemon needs the update, or it refused the token. Each peer has 12 s in all for
the list, its probe included, and a peer that does not say who it is within 2 s
is not asked. The join shows an engine once: when two daemons report the
same engine ID, the engine is listed under the daemon whose machine runs
it, and the other daemon shows it as "also reachable here". The case is
Docker Desktop's WSL integration, which gives a WSL distro a socket to the
Windows engine: the Windows daemon owns that engine, and the verbs of D10
go to it. The detail reads (inspect, history, origin, diff) are routes
of the same family. The page sends a detail read to its own daemon, which
answers it or forwards it on the peer link to the daemon that hosts the
engine.

**D10. The operations are verbs of a fifth effect class, Engine** (amends
ADR-0036 §2): a call to a container engine of the daemon's own machine that
is not one of the D9 reads, because it changes the engine, takes seconds, or
shows a secret. The daemon makes it directly through `ralphy-containers`.
No repo is involved, no `ralphy` child is spawned, and the run lock does
not apply. The verbs are new rows of the verb registry, under the `engine.`
name space, because `project.remove` and the `image.` verbs already name
Ralphy projects and workspace images: `engine.container.start`,
`engine.container.stop`, `engine.container.restart`,
`engine.container.remove`, `engine.compose.remove` (a **compose project**),
`engine.image.remove`, `engine.volume.size` and `engine.container.reveal`
(D17). The page sends a daemon, an engine, a kind of object and an ID. The
daemon checks the shape of each before it reaches the engine.

A stop and a restart give the program of the container its own stop time
(`StopTimeout`). When the container names none, it is the default of the
engine: 30 s for Windows containers, and 10 s for the others. Podman 3.4.4 restarts with a time of 0 when the
call names none, and so kills at once (measured), so a restart on Podman
always names the time. Docker reads it from the container.

*Amendment of 2026-12-27: a restart can be a stop and then a start.*

- **WSL containers.** Stop is the call of the engine API, with the container's
  own stop time, and start is `wslc start` (D4). A restart is both. Stop does
  not use `wslc stop`: it keeps the stop time too, but it does nothing to a
  container that runs and that the service of Windows believes to be stopped,
  as one that an older Ralphy started. After the stop of the API, `wslc start`
  repairs such a container.
- **Podman.** The restart of 3.4.4 takes the published port before its old
  helper lets it go, and leaves the container stopped (8 of 8 with a published
  port); a stop and then a start worked 12 of 12 times. So a restart is these
  two calls, and the call that names the time is not used. When the start says
  that the port is in use, the daemon waits 500 ms and tries again, at most 3
  times.
- When that start fails, the reply says that the container is stopped
  (`left_stopped`), with the cause. The operation goes on when the page that
  asked for it goes away.
- **Limit.** The 50 s of D21 hold for the two parts together, and the last 10 s
  of them are for the start. So the stop has at most 40 s. A container whose stop
  takes longer is stopped by its engine and is not started again; the reply says
  that the engine did not answer in time. A start that is late after a good stop
  says `left_stopped`, as one that fails.
- **A container made with `--rm`** is removed by its engine when it stops, with
  its volumes that have no name (measured on the three engines, part F of the
  spike). A restart that is a stop and then a start would lose it, so it is
  refused before the stop: "This container is removed when it stops." It is
  refused too when nothing says whether a stop removes the container. Docker and
  Podman say it in `HostConfig.AutoRemove`. The engine of WSL containers says
  `false` for `wslc run --rm`, because the service of Windows removes that
  container: the first bit of `Flags` in the label of `wslc` (D19) says it.
  Overview has the line "Removed when it stops". Stop does what the engine does,
  and the pane then says that the container was removed. Podman loses such a
  container in its own restart too.
- **What Ralphy does not prevent.** The restart of Docker keeps a container made
  with `--rm` when its start works. When that start fails, Docker removes the
  container. Docker removes it also when its first start fails. Both are one call
  of the engine, and nothing tells before the call that the start will fail.
- **The stop of the daemon.** Once it began, no operation and no shell begins,
  and a restart that has not begun its stop is refused. The operations that run
  have 5 s to end, as the cleanup of the shells has, because
  `ralphy daemon stop` ends the process after 10 s. One that still runs then is
  cut: the log names its engine and its container, and its `wslc start` is
  ended. A restart that is cut can leave its container stopped.

*Amendment of 2026-12-28: the verbs that remove.* The page sends the `target` (the
ID of a container, the name of a project or the ID of an image) and the `items`
that the operator confirmed: at most 500, each with its kind and its ID, and an
image with the tags that the plan showed. An item twice, of an unknown kind, or
with an ID of a wrong form is refused before any engine is asked. The reply has
three lists: `removed`, `kept` with the reason of each, and `unknown`.

- The removal goes on when the page goes away. When the daemon stops, no new step
  begins. The step that runs has the 5 s of the other operations. An item whose
  step has no answer is in `unknown`, never in the other two lists.
- One line in the audit log names the engine and the target, for each verb. The
  target of an image is its ID. Its tags are beside it as the page sent them, and only
  in the form of an image name: the page can be wrong about them, and the ID not. The
  line has the number of confirmed items of each kind (`items`), and the name of each
  confirmed volume (`volumes`), so that the removal of a volume whose data is missed can
  be found. The line of a container or a project also has the ID of each confirmed image
  (`images`). Each of these lists has at most 50 names, and then how many more there are.
- A volume of the plan has `created`, the time that the engine gives. The page sends it
  back, and a volume with another time is kept as changed (D16).
- An item in `unknown` also says that its container was stopped, and which tags of the
  image are gone. When the engine gives no answer before the first step, the reply says
  that no removal was sent.
- A restart that the stop of the daemon cuts after the stop of the container says
  `left_stopped`.

*Amendment of 2027-01-02: an **engine removal** belongs to the daemon.* An operator
removes many containers at one time and does not wait in front of the dialog, and a page
that is loaded again, or another device, must see what goes.

- `engine.containers.remove` takes 1 to 100 containers, with their IDs in one `target` and
  a `,` between them. An ID twice is refused. `engine.volumes.remove` and
  `engine.networks.remove` take volumes by their names and networks by their IDs in the
  same way, and each item that they confirm is one of the target. Each verb answers at once with a number, and the
  daemon removes them to the end. `engine.container.remove` stays for a page or a daemon
  that is older.
- Each read of the engines says with `removes` what its daemon removes this way, with
  `removing` what goes now, and with `removed` what the last engine removal left. These fields are
  optional, so the peer protocol does not change. A caller with a bearer gets the first
  one only, as it may not read a plan.
- `removing` also names a removal of a project or an image, whose verb still answers at the
  end and leaves no `removed`; one from before stays.
- `engine.removal.cancel` begins no new step. What has begun goes to its end: a container
  that was asked to stop is removed. The rest is kept with the reason `cancelled`.
  `engine.removal.close` forgets what a removal left, for every page. Both name the number,
  and one that is over changes nothing. Their audit line has that number as its target;
  the engine and the time name the removal, because only one runs on an engine.
- The daemon keeps this in memory. When it stops, the rest stays and the result is lost:
  the list shows what is there.
- The audit line of a removal also has the ID of each confirmed network (`networks`), and
  that of several containers the name of each (`containers`).

*Amendment of 2027-01-02: several rows of the list.* The page ticks rows, at most 100.

- Start, Stop and Restart of several are one verb for each container, four at a time. The
  page sends them, so a page that closes sends no more. What was not done is named and keeps
  its tick. Stop and Restart of two or more ask first. Each container
  is looked at again before its verb: one that lost its tick, or whose state offers the
  operation no more, is left out.
- A removal of several is one plan and one engine removal, of one engine. So a volume that
  only these containers share can go, and one that another container uses stays.
- A row that the list does not show any more, after a search, a filter or a read, loses its
  tick: nothing is done to a row that the operator cannot find. A folded group keeps its ticks.

**D11. An Engine verb for a peer is relayed** on the peer link, through
`/api/peer/command`, as the registry verbs are (ADR-0036 amendment of
2026-09-30). The control is the peer's bearer token: a peer daemon is
trusted as much as the local daemon (ADR-0072, trust zones), and it can
already open a console on that machine. The peer serves the verb against its
own engines and never routes it again. The daemon that runs the operation
writes the audit line, with the device and the daemon that relayed it. The
relaying daemon writes no second line. It writes the one line of an operation
that it could not send, because the peer has none. It waits 55 s for the reply.
After that time, or when the link drops, the result is unknown, and the
operation is not sent again. "Not sent" is said only when that is certain: the
peer was not reachable or refused the request, or no connection was made. The
two names travel as the headers
`x-ralphy-relayed-device` and `x-ralphy-relayed-by`, which count only with the
peer's bearer token. A shell on a peer is relayed and audited in the same way,
also when it could not be sent.

**D12. A console token and an MCP tool cannot call** the routes of D9 or
the verbs of D10. Only an operator session can.

### Reading and refresh

**D13. The view subscribes, and only a subscription makes a daemon watch.**
When the view opens, the page opens a containers subscription, a **socket
channel** of its own `/ws` (ADR-0082), for each daemon it shows. For a peer, the page's daemon holds one
subscription to that peer's channel on the peer link while at least one of
its pages holds one, and drops it 30 s after the last one goes; that
subscription is how a peer knows that a view is open. A peer whose channel is
connected has nothing to say after a read of its list that failed. So the
page's daemon sends the page a `containers.dirty` for that peer after 5 s, then
10, 20, 40 and 60 s, until a read works or the page closes the view. A peer
whose channel is not connected gets none: its return is news. The socket channel
carries
`containers.dirty`, the load samples of D14 and the frames of a log follow,
each tagged with its daemon and engine; a peer's frames are forwarded by the
page's daemon.

While a daemon has a subscriber, it watches `/events` of each of its
engines, on a stream of its own (an engine tunnel of its own for `wslc`). It groups
the events for 250 ms and sends `containers.dirty`. After a stream
reconnects, it reads the whole list again, because events are lost while
the stream is down. An idle engine sends no event, so the daemon checks a
watched engine with a `ping` every 60 s and reconnects its stream when the
`ping` fails. With no subscriber, no daemon watches or reads anything for
the view.

**D14. Load is sampled only while the view is visible,** by one sampler for
each daemon, whatever the number of pages and devices that subscribe.
Engine containers: one **load sample** every 5 s, at most 50 running
containers in each, the CPU percent computed by the daemon from two load
samples, because a one-shot engine sample has no previous value. A `wslc`
engine is sampled the same way, through its engine tunnel.

The budget, while the view is visible, with 30 running containers: the
daemon spends at most 1 % of one core on load. The spike measured 0.16 to
0.44 % through an engine tunnel (T5) and 0.2 % through Docker Desktop's pipe
(B1), with idle containers; slice 1 measures it again with busy ones. With
no subscriber it spends nothing. The engine's own work to compute the stats
is outside the budget and grows with the containers sampled (about 5 ms of
CPU per container per load sample in the `wslc` VM, about 3 % of one core
with 30); the cap of 50 containers per load sample bounds it.

ADR-0107 replaces the machine part of this rule (the next paragraph): the
crate `ralphy-machine` reads it, always, and the view uses its `meter`.

The machine: one native call per platform, from a module of its own in
`ralphy-proc-util` (`GetSystemTimes` and `GlobalMemoryStatusEx` on Windows,
`/proc/stat` and `/proc/meminfo` on Linux, `host_statistics64` and `sysctl`
on macOS). Its CPU is time spent, as `GetSystemTimes` counts it; it differs
from Task Manager's "Processor Utility" by a few points, and the view does
not claim to match it. The header of a host shows the machine's load, never
the sum of its containers: a Docker Desktop engine runs in a virtual machine
whose limits are not the machine's. The engine row shows the engine's own
CPUs and memory from `/info`. On a WSL peer, the machine is the WSL virtual
machine, and the view labels it so. The memory signal that ADR-0083 plans
belongs in the same module; it reads other system signals.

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
The page names the engine and the reference, and the daemon makes the argv. A
reference with a user name and a password in it does not fit the grammar, and a
reference that does not fit is written nowhere. At most four pulls run at the same
time in one daemon. A pull leaves nothing behind, so its end has no cleanup; it
ends with its page and with the daemon, as a shell does. On a peer the open is
relayed (D11).
When the engine's CLI is not on the `PATH`, the button is disabled and says
why. `exec -it` asks the terminal for the cursor position before it starts
the shell; the ADE's terminal answers, so no change is needed there.

The daemon asks the engine which shell the container has before it opens the
console. When the engine finds neither, nothing is started: the window says
"This container has no shell.", with the words of the engine under "More
detail", and there is nothing to clean up. Docker and Podman 3.4.4 give exit
code 127 for a program that is not there, and `wslc` gives 126; all three say
`not found in $PATH` (measured), and the daemon asks for both the code and
these words. After any other failure it opens `sh`, as before.

The shell does not end with its client: on Docker and on `wslc`, a killed
`exec -it` client leaves its shell running in the container (spike W6, D4),
and the engine API has no call to stop an exec process. So the shell is
started with a token in its environment (`exec -it -e
RALPHY_SHELL=<token>`), random for each console; the token is not a secret.
The process registry keeps the token with the console. When the console
ends, the daemon ends the client first, and types nothing into the shell,
because a program in the foreground (an editor, a database shell) would
read it.

Then it makes one exec through the API, with a fixed script and the token as
an argument. The exec has no extra privilege and names no user, so it runs
as the engine's default user, as the shell does. The script:

1. finds each process whose environment holds the token, keeps its session
   ID, and sends it a hang-up;
2. 2 s later, kills each process that holds the token or is in one of those
   sessions. It never takes session 0 or the session of PID 1;
3. prints how many of them are left.

The session is needed because a process of another user hides its
environment, also from user 0: an engine does not give `CAP_SYS_PTRACE` by
default. For the same reason an exec as user 0 is rejected: it missed the
shell of a container that runs as user 1000, and ended with exit code 0. A
`Privileged` exec left nothing, and is rejected too: it runs the `sh` of an
image that nobody checked with full rights over the host.

When the number is above 0, or the exec fails (an image with no `sh`, or
without `cat`, `grep` or `sleep`, which the script needs; a Windows
container), the console says that the shell may still run in the container.
The daemon tries again after 5 s, 30 s and 2 min. These tries may search for
the engine, also when no page shows the engines. When they fail too, the
daemon starts no search for the shell: it tries again when the engine
answers a search, at most 10 times. Then it forgets the token, so a shell that
cannot be ended does not cost an exec for ever. A missing `sh` or tool is
final and is not tried again: the image of a container does not change. A
container that is gone or stopped has no shell, so that is a success. A stop of the daemon waits at most 5 s for the cleanups,
and never for a later try. After a daemon restart, the tokens of consoles
that no longer run are swept the same way, once their engine answers.

**Limit.** The cleanup finds a process by the token or by the session of a
process that holds the token. A process that left the session and changed
its user (`setsid setpriv --reuid 1000 …`) stays, and so does one that left
the session and cleared its environment. A process of another user also stays
when no process with a readable token is left in its session. The script does
not see these processes, so it prints 0 and the console says nothing.

### Removal

**D16. A removal shows the whole list before the operator confirms it.**
Named volumes are never selected by default. A network is offered only when
no other container uses it, and an image only when no other container uses
it. `engine.compose.remove` removes the containers and the networks that
carry the label of the compose project, so it works when the compose file is
gone. An image that a container uses cannot be removed: the view names the
containers, and offers no force.

*Amendment of 2027-01-02, as a decision of the operator: a volume and a network can be the
target.* What a removed container leaves was in the lists, and nothing could remove it.

- Their plan has only what is named. One that a container uses, also a stopped one, is not
  offered, and its row names the containers. The check right before each call is the same.
- A network that the engine made is never offered (`built-in`). The list says which ones
  these are, so that they are not shown as unused. On Windows, a network with a driver that
  Docker offers to nobody counts as one too, such as `Default Switch`: read in the source,
  not measured.
- A container that the engine does not list, as Docker Desktop can hide those of its
  extensions, is not named. The engine refuses a volume that it uses. It does not refuse a
  network when that container is stopped.
- No engine records who used a volume before. The page says `Unused`, and never that it is
  safe to remove.

*Amendment of 2026-12-28, after the measurements of part G.* Nothing brings back
what a removal takes. So in doubt an object is kept, and the reply says why.

- **The plan** (`GET /api/containers/removal`) has every object that can go. Each
  item says if it is offered, if it is selected, and why it is not offered. It is
  a read, but a caller with a bearer is refused, as for the verbs.
- **A volume that the engine made** has no name of its own. On Docker and `wslc` it
  is one that the settings of the container do not name, and that has the label
  `com.docker.volume.anonymous` or a name of 64 hex digits. On Podman, `Anonymous`
  says it. A name of 64 hex digits alone is no proof: an operator can choose one.
  Such a volume is selected only when no other container mounts it, also a stopped
  one. With
  `--volumes-from` nobody can tell for whom it was made, so it is not selected. On Podman
  the settings name every volume, so an anonymous volume that the operator gave to a
  second container looks the same. It is older than that container, and Podman makes its
  own ones after theirs: an older one is not selected (G10).
- **A container made with `--rm`** loses such a volume at its stop. The volume is
  in the plan as one that goes with the container, not as a choice. When it is not
  confirmed, the container is kept and nothing is stopped. On Podman every anonymous
  volume goes this way, whoever gave it to the container, and the plan says so. A volume
  that goes with the stop is unknown as long as the container is: it is never reported as
  kept then.
- **When nothing says if a stop removes the container** (a WSL container with no label of
  `wslc`), the volumes that could go must be confirmed too. If the container is still
  there 10 s after its stop, it is removed as any other. If the engine then keeps it, the
  reply says that it is stopped.
- **An image** goes with all its tags, and the plan shows each of them. It is not
  offered when a container uses it, also a stopped one, or when another image is
  built on it: the history of the other one goes on from its own, as in the Images list
  (D18), or the engine names it as the parent. When one history cannot be read within the
  5 s of an extra read, no image is offered, and the row of the image says why; the rest of
  the plan stays usable. Podman removes the parents with no tag together with an image:
  they are in the plan, and when one is not confirmed the image is kept.
- **A container that another one needs**, and the infra container of a pod, are not
  offered. "Needs" is on every engine a network, IPC, process, UTS or user namespace of it
  (`container:<id>`), and on Podman also all that its own API lists as `Dependencies`: a
  cgroup namespace and `--requires` too. Podman stops such a container and only then refuses
  the removal. Docker and `wslc` remove it, and the other one cannot start again. Containers
  that go together do not hold back each other: the one that needs goes first.
- **A volume on Podman goes only by its exact name.** Podman has no ID for a volume, and its
  removal takes "the full name or a unique partial name"
  ([documentation](https://docs.podman.io/en/latest/markdown/podman-volume-rm.1.html)): when
  the exact name is gone, it removes the only volume whose name starts with it (G8). Its
  [issue 23943](https://github.com/podman-container-tools/podman/issues/23943) is open, and
  the change that would end it,
  [PR 24027](https://github.com/podman-container-tools/podman/pull/24027), was closed and not
  merged. Names such as `app` and `app_data` are common, so such a volume is offered as any
  other. Right before the call, with nothing between, the daemon lists the volumes and
  compares the name and the time. When the volume is gone, it sends nothing, and the volume
  counts as removed. A few milliseconds remain between that list and the call, in which
  another program can remove the volume. So the daemon lists the volumes again after the
  call. When one that Podman can take in its place is gone too, the reply names it (`gone_too`), the dialog says
  "Volume … is gone too.", and the log has a warning. Nobody can know who removed it, so
  nothing says it. When that second list fails, or the time ends before it, the reply says
  so (`alike_unchecked`), and what became of the confirmed volume is still in it. After a
  `DELETE` with no answer in time, the few milliseconds become as long as Podman takes:
  while that `DELETE` is unanswered and its volume is still listed, a second removal of the
  volume can take the one whose name starts with it. That comparison ignores the case, and `_` is any character, because later
  releases ask their database that way.
- **Several containers** have one plan, as the containers of a project. So a volume or a
  network that only they use is offered, and one that another container uses, also a stopped
  one, is not.
- **A project** is matched by the exact value of its label. The networks that the
  engine made for itself are in no plan.
- **One removal at a time** runs on an engine in a daemon. A second one is refused at once
  and says that nothing was removed (amended 2027-01-02: before, it waited up to 40 s). The
  page offers no other one on that engine while one runs.
- **The removal** goes in the order containers, networks, volumes, images. Before
  each step the daemon reads again what this step decides on, and keeps an item that
  changed, that got a new user, or that was not confirmed. It never uses force,
  `v=1` or a prune, and removes an image with `noprune=true`. An object that is
  gone already counts as removed.
- **What only that second read protects:** the engines remove a network that only
  stopped containers use, and a tag that moved to another image. Between the read
  and the removal there is a short time in which another program can change them.
- **What a step reads:** always the containers, which use all the rest; for a network, a
  volume or an image also the list of its kind; for a container the volumes, when its stop
  can take one. What an engine never changes for an ID, as the settings of a container and
  the history of an image, is read once in a removal.
- **What Ralphy does not prevent or does not know:**
  - A removal that ends early leaves what it did not reach: networks, volumes and images
    whose containers are gone. The reply names each one. The networks and the volumes of a
    project that has no container any more are in the lists of D9, not in a plan of the
    container.
  - Another program, or a second daemon that reaches the same engine, can remove at the same
    time. The turn of one removal is inside one daemon.
  - An engine also takes a full ID for a name. An object whose name is the 64 hex digits of
    the ID of another one could be found for it when that one is gone (read in the source,
    not measured).
  - No engine says that a container uses the mount namespace of another one. The time of a
    volume is in whole seconds: two volumes with one name in one second look the same.
    When the engine or the driver of a volume gives no `CreatedAt`, a volume that was made
    again with the confirmed name is not told apart.
  - A container that cannot be inspected holds back the removals: nothing says what it uses
    or needs. The message names the container when it is known.
  - A network has no time that is checked. Podman can make the ID of a network from its
    name, so a network that was made again with the same name has the same ID there.
- **A project whose containers name two folders** may be two projects with one name. The
  dialog says that its containers come from different folders.

### What the view shows

**D17. Secrets are removed by the daemon of the host, before it answers,
by a list of the fields that may be shown.** An answer carries only the
fields of that list: names, IDs, image references, states, times, sizes,
ports, networks, mount destinations, the names of environment variables,
the keys of labels, the values of the labels that D9 and D18 need (the
compose project, service and working folder, the build context), and the
program of `Cmd` and `Entrypoint`, and the mount point of a volume when it is
the engine's own `volumes/<name>/_data` folder (any other folder is a mount
source). Every other value is replaced by a mark:
the values of the environment, the arguments of `Cmd` and `Entrypoint`, the
health check, the other label values, mount sources, the values in the
`ENV` and `ARG` lines of an image history and of a rebuilt Dockerfile, and
the values in a rebuilt `run` command. No answer of D9 carries a raw
inspect document. To see the marked values of one container, the operator
calls `engine.container.reveal`; its audit line names the container and
holds no value. A shown value is not kept in the page's storage and never
goes to a log line. Logs are shown as the engine gives them: a secret that
a program prints in its log is not removed.

*Amendment of 2026-12-27, a decision of the operator: the text of an error is
shown.* When an engine cannot be read, or an operation or a shell fails, the
reply has the short cause, and beside it `engine_text`: what the engine or its
program (`docker`, `podman`, `wslc`) said, with paths and all it says. The page
shows it behind the button "More detail". The reason: the short cause alone
sent the operator to the log of the engine, for a port or a path that the
engine had already named. This changes D17 for the text of an error only. Its
limits:

- it is the message of an error reply, the error of the connection, or the
  error output of the program, and never the body of an answer that could not
  be read, which can hold any value of a container;
- it is at most 4 KiB, with a mark where it is cut, and the page writes it as
  a text node;
- it is in no log line, no audit line and no stored file;
- a caller with a bearer gets none, with one exception, the relay. The daemon
  of the page adds the header `x-ralphy-relayed-device` to what it asks of a
  peer, only when its own caller is a signed-in page, or the local page of a
  daemon with no login. The header names the device, or is `unknown`. A peer
  gives the text to a machine bearer with that header, and to no other bearer.
  A bearer that calls the daemon of the page gets no text, from any host. The
  header is no security border: who holds the token of a machine is trusted as
  its daemon (D11, ADR-0072). It keeps the text away from a caller that did
  not ask for it. The text is in no log line and no audit line of either
  daemon. The places are the list, the detail, the reply of an Engine verb and
  the `session-end` of a shell.

*Amendment of 2026-12-27: the origin and the values of a container.*

- **Build arguments in a `RUN` line.** An image history keeps the values of the
  build arguments in front of each command: `|2 TOKEN=abc MODE=x /bin/sh -c …`
  from the classic builder, `RUN |2 TOKEN=abc MODE=x /bin/sh -c …` from
  BuildKit (measured with Docker 28.1.1). Those values are marked, also when
  they hold spaces. When the names cannot be known surely, the whole part in
  front of the command is marked, and when the start of the command cannot be
  known, the whole line. The command itself stays as it was written: a secret
  that a person typed in it is shown. One case is not told apart: the classic
  builder, a `RUN` with no shell, and an argument whose value holds the text
  of a shell call. The end of that value is then shown as the command.
- **A committed container in an image history.** `docker commit` writes the
  whole `Cmd` of the container as the text of the new layer, with no sign that
  it is one: `mysqld --password=secret`. So a text of a layer is shown only when
  a builder surely wrote it: it has the mark of the classic builder (`#(nop)`),
  the comment of BuildKit, an instruction in capitals, or it is a `RUN` in a
  known form (build arguments, or a known shell). Any other text is
  `RUN •••`. The new image has the same `Cmd`, so a text that is equal to it is
  a commit, also with a shell: that line has the program and a mark, or only a
  mark when the image has an entrypoint, whose arguments the words are then. One
  case is not told apart: a commit of `/bin/sh -c <command>` whose image got
  another `Cmd`, from `--change`, from a later build or from a later commit. Its
  text is that of a `RUN` of the classic builder, and is shown as one (docs/research/containers-spike-0105.md, part E).
- **The other lines of a rebuilt Dockerfile** show names, paths, ports, a
  user, a signal and a maintainer, as this list allows. The builders write a
  variable in such a line as its value (`WORKDIR /srv/$X`), so a person who
  used a secret as a folder or a user name sees it there.
- **The networks of a container** show the name, the driver, the address, the
  gateway and the aliases, and the name, the address and the aliases of each
  other container of this host on the same network.
- **The reveal on a peer.** `engine.container.reveal` goes to a peer as each
  Engine verb does. Each daemon checks its own request: the daemon of the page
  sends nothing to the peer when the page is on a connection where a secret may
  not go, and the peer refuses a relayed request that came on one. The audit
  line is on the peer, and is written before the values are read. A caller with
  a bearer gets no values; a relay gets them only with the header
  `x-ralphy-relayed-device`. The values are in no log line, no audit line, no
  stored file and no error of either daemon.

**D18. The origin of a container is read in this order:**

1. When the labels of the compose project or of the image build name a path
   inside a registered project of that host (the path is confined as a
   write path is, `confine.rs`), the view opens the real compose file and
   Dockerfile in the editor.
2. Otherwise it shows a **rebuilt Dockerfile** from the image history,
   marked as approximate. The lines whose source is lost (the source path of
   `COPY` and `ADD`, the build stages before the last one) are marked.
3. It also shows the `run` command rebuilt from the container, and the
   files the container changed since it started (the container diff).

*Amendment of 2026-12-27:* no known label names the Dockerfile. So the real one
is named only when compose built the image (the image itself has the label of the
service) and exactly one of `<working folder>/<service>/Dockerfile` and
`<working folder>/Dockerfile` is in a project. Then there is no rebuilt one. A
path of a label is not looked up when it is relative, longer than 4096 bytes, or
may be on another computer (`\\server\share`). A path in no project is not
in the answer. The container diff has at most 500 entries.
The run command says whose quotes it has, those of PowerShell on Windows and of a
POSIX shell elsewhere.

**D19. A published port offers "Copy address" always, and "Open"** only when
the page's own address is a loopback name and the container is on the
daemon the page talks to: then "Open" opens `http://localhost:<port>`. A
page reached through a dev tunnel has the dev tunnel's address, so it gets
no "Open". When
ADR-0090 is built, "Open" calls its `port.preview` verb with the port the
view already knows; a port of a peer waits for the later decision that
ADR-0090 D12 names.

*Amendment of 2026-12-27.* The Network tab has "Copy address" on each row with a
port of the host, and "Open" beside it where the rule above allows it. The Ports
tab of Resources keeps one action for each row (ADR-0107 D16).

The engine of WSL containers knows only the port inside its virtual machine
(`0.0.0.0:20002`), which nobody can use. The port of Windows is in the label
`com.microsoft.wsl.container.metadata` that `wslc` writes: JSON, with
`BindingAddress`, `HostPort`, `VmPort`, `ContainerPort`, `Protocol` and `Family`
for each port under `V1`. The list, the detail, Network, "Open", "Copy address"
and the rebuilt `run` command all show that port. Whoever makes a container can
write the label, so at most 64 KiB of it are read, and an entry counts only when
its address, ports and protocol are valid and it names a binding that the engine
reports. Without such an entry the container shows no port of the host, and
never the one of the virtual machine. The value of the label itself stays hidden
(D17). For a port that Windows chose (`-p 8080`), the label has 0, so Network
shows the port of the container with "Windows chose the port", and neither "Open"
nor "Copy address".

**D20. The load lines are drawn by the chart module of ADR-0106.**

### Limits and the switch

**D21. Every read and stream has a constant** (ADR-0072 D11):

- 2,000 containers per engine;
- the counts of images, volumes and networks are a read of their own, `kind=counts`,
  so that they do not hold back the containers: each of the three lists of an engine
  has the 5 s of an extra read, and a page asks at most once every 5 s;
- a log follow starts at the last 500 lines, and a frame holds at most
  64 KiB; the page keeps the last 5,000 lines, and at most 8 MiB of text;
- *amendment of 2026-12-28:* a page can ask a log follow to start with more lines,
  `tail`, at most 5,000: "Load earlier lines". A peer of an older version sends 500.
  The search in a log looks only in the lines that the page has;
- the page follows a log again by itself when its container runs again, with at
  least 2 s between two such follows. The lines on the page stay, and only the
  new ones are added, so a reader who scrolled up is not moved;
- a history or a detail answer is cut at 1 MiB;
- of the container diff, at most 16 MiB are read, and then the answer says that
  some items are left out;
- the files of a container are looked for in the projects for at most 3 s, and
  then the answer names none;
- an API call has a timeout of 10 s (the `bollard` default of 120 s is not
  used); a stream has none, and D13 checks it;
- a start and an exec have 20 s; a stop and a restart have the stop time of the
  container and 10 s more, and at most 50 s in all, below the 60 s in which the
  page gets a reply; a start that comes after a stop has at least 10 s of them;
- a removal whose verb answers at the end has 50 s for all its steps; an
  item whose step did not begin is kept. An engine removal (D10) has no limit for the
  whole: each of its calls has its own, and the stop of a container has at most 50 s;
- an engine removal is of at most 100 containers, volumes or networks.
  It has at most 500 items, and an image at most 100 tags (D10);
- at most four pulls run at the same time in a daemon (D15);
- the stop of the daemon waits 5 s for the operations that run (D10);
- the text of an error is at most 4 KiB (D17);
- an engine tunnel must be healthy within 5 s (D2); an endpoint answers within 2 s
  and the search ends within 3 s (D5);
- the volume size is read only by `engine.volume.size`, because
  `/system/df` can take seconds;
- *amendment of 2026-12-29, a decision of the operator:* the page asks for the
  sizes by itself when it first shows the volumes, and again after a Refresh, one
  engine at a time. A change of the list alone asks nothing. The list does not wait
  for them;
- *amendment of 2026-12-29:* the page draws a log at most once a frame, and lays
  out only the lines in view while the lines do not wrap.

**D22. The view is on when an engine is found,** and a switch in Settings
turns it off for that daemon. With it off, the routes of D9 answer "off"
and the verbs of D10 are refused. `GET /api/containers` with `only=state`
answers the switch alone, with no engine, no search and no engine call: the
setting and the rail button read it.

### Tests

**D23. Tests reach an engine through a fake on the transport seam.** A
helper binary, `engine_test_child` (docs/TESTING.md, "What may be faked"),
serves recorded Docker Engine API answers over its standard input and
output, from `tests/fixtures/` (the shapes the spike recorded). The tests
plug it in through the same custom transport as the engine tunnel, so they
run on every platform, the Linux suite of a pull request included. They
cover negotiation (D3), the engine states (D7), the removal of secrets
(D17), the shape checks of the verbs (D10), and a tunnel that dies (D2). A
test against a real engine is an `#[ignore]` probe that a person runs, for
example after a WSL update.

## Slices

The decision is built in this order. Each slice ships on its own.

0. **Spike.** Done 2026-12-19, `wslc` first, because the operator wants it
   in place of Docker Desktop. Results:
   [docs/research/containers-spike-0105.md](../research/containers-spike-0105.md).
1. **Read, Docker API, local daemon:** discovery, the list, events, logs,
   the load of the containers and of the machine, the D17 list, and the
   test fake of D23.
2. **Read, WSL containers:** the engine tunnel. The tunnels left after the
   daemon is killed (T6) and the pool's idle timer (T7) are measured.
3. **Verbs and the shell:** start, stop, restart and the ephemeral console.
   The cleanup exec of D15 is measured (D8).
4. **Peers:** the joined read, the forwarded streams and the relayed verbs.
5. **Origin and the other lists:** images, volumes, networks, the rebuilt
   Dockerfile, the container diff, and `engine.container.reveal`.
6. **Removal and pull:** D16 and the pull console.
7. **Charts and "Open":** the load lines (ADR-0106) and `port.preview` when
   ADR-0090 is built.

## Consequences

- ADR-0036 §2 gains a fifth class, **Engine**: a call to a container engine
  of the daemon's own machine, made by the daemon directly through its one
  owner. Its verbs are under the `engine.` name space.
- ADR-0050 gains one exception: an ephemeral console is never a desk item.
- ADR-0072 D9 gains an amendment: a local engine socket or pipe, and the
  engine tunnel, are not an outside service on a network. They keep a
  timeout, a cap and a checked shape, without HTTPS. ARCHITECTURE.md §9
  gains the row "Container engine → daemon and ADE".
- `ralphy-proc-util` gains a feature of `windows-sys`
  (`Win32_System_SystemInformation`) and a module with `unsafe` FFI
  (ADR-0072 D13).
- docs/TESTING.md, "What may be faked", gains the container engine fake of
  D23.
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
- **Read `wslc` through its CLI, alone or as a fallback of the engine
  tunnel.**
  Rejected: its stats are text sampled over 2 s (6.1 s with 30 containers),
  it reports no image event, the labels in its list are one string that
  cannot be split, and it has no image history and no diff. As a fallback it
  would be a second full reader for a failure the spike never saw, and it
  would not catch an engine tunnel that starts and then hangs. A failed
  engine tunnel is a D7 state instead.
- **Reach the session's API with one `session run curl` per call, or one
  `session run sh` per load sample.** Rejected: a process for each call
  cost about 1 s of CPU per load sample with 30 containers, and one script
  per load sample 55 ms, against 9 ms for an engine tunnel (spike B1).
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
  more `unix://` endpoint of the `Socket` transport in the D5 search; and a
  native reader over the `container` CLI would be a new variant of the D2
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
  it. A change shows as the D7 state "engine API not reachable" (D2).
- The first `wslc` call after the session's virtual machine stops.
- An endpoint whose engine is starting or does not answer.
- A current Podman release, and Podman with a systemd user session.
- Apple container on macOS 26, through socktainer and through its CLI:
  issue #1574 has the script and the checks for a person with a Mac.

Measured on 2026-12-26 (spike results, T6, T7 and D8):

- The tunnels after the daemon is killed: none was left. The sweep of D4 ends
  a marked tunnel of another marker ID and keeps those of the current one.
- The pool's idle timer: an idle time of 15 s and a cap of 2 idle tunnels. An
  idle tunnel closes within 30 s, with no later request.
- The cleanup exec of D15: on Docker and on `wslc` it leaves no process of
  the shell, and keeps the processes without the token, in four cases:
  `busybox` and `debian` as root, `debian` as user 1000, and a root shell
  with a child that runs as user 1000. One process outside the limit of D15
  stayed, as expected.

Measured on 2026-12-27 (spike results, B2):

- The load budget of D14 with 30 busy containers, over 60 s, in a release
  build: 0.10 % of one core for Docker through its pipe, and 0.08 % for WSL
  containers through engine tunnels. The limit is 1 %.

## Compliance

- D1: to be checked by a new test in `crates/xtask/tests/crate_dependencies.rs`
  that reads the full `cargo metadata` graph, external crates included: no
  package but `ralphy-containers` depends on `bollard`, and
  `ralphy-containers` depends on no workspace crate but `ralphy-proc-util`.
  `core_and_adapters_keep_their_dependency_edges` cannot check this alone: it
  keeps only workspace packages.
- D2: checked by the compiler: exhaustive `match` on the transport and the
  engine kind.
- D4: to be checked by a new ratchet in `crates/xtask/tests/ratchets/`: the
  string literals `"docker"`, `"docker.exe"`, `"podman"`, `"wslc"` and
  `"wslc.exe"` occur in production code only under
  `crates/ralphy-containers/src`, with three named exceptions: the environment
  probe in `crates/ralphy-core/src/environment.rs`, which reports the
  installed version, and `crates/ralphy-machine/src/cgroup.rs` and
  `crates/ralphy-machine/src/ports/system.rs`, which hold labels and start
  nothing. The existing `spawn_sites_match_the_baseline` counts
  only `Command::new("<program>")`, so it cannot see an argv given to a
  console.
- D6: to be checked by a unit test of the endpoint filter in
  `ralphy-containers`: a `tcp://` or `ssh://` endpoint, and a pipe with a
  server name (`npipe:////server/pipe/docker_engine`), yield the
  "not supported" state and no call.
- D10: to be checked by a test of the verb registry: each Engine verb is
  under `engine.`, and `project.remove` and the `image.` verbs keep their
  meaning.
- D12: to be checked by a test in `crates/ralphy-daemon/src/tests/`: a
  console token is refused by each route of D9 and each verb of D10.
- D17: to be checked by a test in `ralphy-containers`, through the fake of
  D23: an inspect document and an image history with a known value in each
  field that is not on the list (environment, `Cmd` and `Entrypoint`
  arguments, health check, label values, mount sources, `ENV` and `ARG`)
  give answers that hold none of them; and by a daemon test: the audit line
  of `engine.container.reveal` holds no value. The text of an error:
  `the_words_of_an_engine_are_kept_and_the_body_it_hides_is_not`
  (`crates/ralphy-containers/tests/engine/calls.rs`) and
  `the_words_of_an_engine_are_in_the_reply_and_in_no_log`
  (`crates/ralphy-daemon/tests/containers/said.rs`).
- D14, the budget: not checked by code; measured again with the `bench`
  probe of the spike (docs/research/containers-spike-0105.md, B1) when the
  transport of a read changes.
- D16: checked through the fake of D23, whose objects can go:
  `a_named_volume_is_never_selected`, `a_removal_takes_only_what_was_confirmed`,
  `podman_never_removes_a_volume_that_only_looks_like_the_confirmed_one`,
  `a_volume_that_goes_between_the_check_and_the_call_is_told`,
  `a_look_for_the_others_that_ends_early_is_told` and
  `each_object_is_looked_at_again_before_it_goes`
  (`crates/ralphy-containers/tests/engine/removal/`), and
  `each_removal_writes_one_audit_line` and `one_removal_at_a_time_runs_on_an_engine`
  (`crates/ralphy-daemon/tests/containers/removal.rs`), and for an engine removal
  `crates/ralphy-daemon/tests/containers/removal/owned.rs`, and for the volumes and the
  networks `apart.rs` in both folders.
- D21: not checked by code: each limit is a named constant, reviewed in the
  PR.
- D3, D7: checked by tests through the fake of D23.
- D23: checked by review: a test of `ralphy-containers` that reaches a real
  engine is an `#[ignore]` probe.
- D5, D9, D11, D13, D14, D15, D18, D19, D22: not checked by code:
  behavior, pinned by the tests of each slice.
- D8, and the effect class of D10: not checked by code: manual, reviewed in
  the PR (the verb half of ADR-0036 §1 has no check yet,
  docs/ARCHITECTURE.md §5).
