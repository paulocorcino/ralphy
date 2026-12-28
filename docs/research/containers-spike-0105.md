# Containers spike (ADR-0105, slice 0) — results

The answers to the plan in
[docs/plans/containers-spike-0105.md](../plans/containers-spike-0105.md).
This file records **observations**. Decisions stay in
[ADR-0105](../adr/0105-the-ade-shows-the-containers-of-each-host.md); the
last section lists the decisions that the results confirm or change.

Session date: 2026-12-19. Raw logs: [containers-spike-0105/](./containers-spike-0105/),
with the account name replaced by `<redacted>`.

| Marker | Meaning |
| --- | --- |
| 🔬 | Observed: a command or the probe ran, and its output is in a raw log. |
| 📖 | Documented only (the command's own `--help`). |

## Machine and versions

| Item | Version |
| --- | --- |
| Windows 11 Pro | build 26300 (10.0.26300.10253), UI language Portuguese |
| WSL | 3.0.5.0, kernel 6.18.58.1-1 |
| `wslc` | 3.0.5.0 (`C:\Program Files\WSL\wslc.exe`) |
| Engine inside the `wslc` session | Docker Engine 25.0.3, API 1.44 (min 1.24), containerd 2.2.4 |
| Docker Desktop | engine 28.1.1, API 1.49 (min 1.24), Linux mode |
| Podman (WSL Ubuntu 22.04) | 3.4.4, compatible API 1.40 |
| `bollard` | 0.22.0 with `bollard-stubs` 1.57.0-rc.29.10.0 |

## How the spike ran

- Shell probes from PowerShell 7 and Git Bash. A latency is the median of
  10 runs.
- A probe program in Rust, kept out of the repo (`.ralphy/spikes/`): one
  binary opens a ConPTY with `ralphy-pty`, the code of the ADE's consoles;
  one binary calls each Docker endpoint with `bollard` 0.22.
- Every object the spike made had the label `ralphy.spike=0105` and a name
  that starts with `ralphy-spike-`. The engine lists before and after the
  spike are equal by object ID (`00-engine-lists.log`). The images the spike
  pulled were removed. The Podman socket was left as found: enabled and
  inactive.

## W — WSL containers (`wslc`)

**W1. Sessions.** 🔬 There is one default session per Windows account,
named `wslc-cli-<account>`. A container that one process starts is listed
by another process tree (Git Bash) and by a hidden detached process, so a
daemon sees the containers an agent starts. `--session <name>` accepts only
a session that exists (`WSLC_E_SESSION_NOT_FOUND` otherwise). The only way
to create a named session is `wslc system session enter`, which opens an
interactive shell and deletes the session when the shell ends 📖. So the
spike used the default session. `wslc info --format json` names the
sessions and the settings file.

**W2. Cost of a call.** 🔬 The session runs in its own utility VM
(`vmmemwslc-cli-<account>`, 924 MB working set) and a `wslcsession` process
that stays. A call does not start a VM.

| Call (default session, warm) | Median | Min | Max |
| --- | --- | --- | --- |
| `container list --all --format json`, no container | 32 ms | 31 | 46 |
| the same, 1 running container | 56 ms | 54 | 71 |
| `inspect <container>` | 35 ms | 33 | 36 |
| `info --format json` | 41 ms | 41 | 56 |
| `stats --all --format json`, 1 or 10 running | 2,005 ms | 1,043 | 2,084 |
| `docker ps -a --format json` (for comparison) | 73 ms | 72 | 84 |

`stats` waits about 2 s to sample, as `docker stats --no-stream` does. With
10 running containers, one `stats --all` call still takes about 2 s and
returns all 10. A busy loop shows `"CPUPerc":"100.14%"`. Not measured: the
first call after the session VM stops, because no command stops the
session.

**W3. JSON shapes.** 🔬 (`W3-shapes.log`)

- `inspect` returns the Docker Engine API shape: `Config.Labels` and
  `Labels` as a map, `Created` and `State.StartedAt` in RFC 3339 UTC, the
  full ID.
- `container list` returns the Docker CLI shape: a short ID, `CreatedAt` in
  local time with a zone name (`2026-12-19 19:48:46 -0300 BRT`), and
  `Labels` as **one string joined by commas**. The string also holds
  `com.microsoft.wsl.container.metadata={...}`, a JSON value with commas in
  it, so the labels cannot be split from the list. Labels come from
  `inspect`.
- `stats` returns **formatted text**: `"CPUPerc":"0.00%"`,
  `"MemUsage":"1.383MiB / 15.58GiB"`, `"NetIO":"1.11kB / 0B"`. The numbers
  must be parsed from text and lose precision.
- `image list`, `network list` and `volume list` use the Docker CLI shape;
  `image inspect` and `network inspect` use the API shape.
- `wslc` has no `image history` and no `diff` command 📖.

**W4. Events.** 🔬 `wslc events --format json` stays open with nothing to
report, writes one Docker-API event per line (`Type`, `Action`,
`Actor.Attributes.name`, `time`, `timeNano`), and does not replay past
events when it starts. It reports container and network events (create,
start, kill, die, stop, destroy, exec_create, exec_start, exec_die,
connect, disconnect) and volume create and destroy, with an empty name.
**It reports no image event**: a pull, a tag and two removals wrote no
line. `stop` took 10 s, because `sleep` as PID 1 ignores SIGTERM; that is
the engine's normal stop timeout.

**W5. Logs.** 🔬 `wslc logs -f --tail 3` wrote the 3 last lines, then one
new line each second as the container wrote it. When the container stopped,
the logs client ended by itself with exit code 0.

**W6. Shell.** 🔬 `wslc exec -it <id> sh` in a ConPTY:

- `wslc` first writes `ESC[6n` (a request for the cursor position) and
  **waits for the answer before it starts the shell**. With no answer, no
  shell starts and the client waits forever. xterm.js answers this request,
  so the ADE's terminal works; the probe had to answer it too.
- The prompt came 96 ms after the spawn. A resize reached the container
  (`stty size` changed from `24 80` to `40 120`). Ctrl-C stopped
  `sleep 555`. `exit 7` ended the client with exit code 7.
- **When the client is killed, the shell keeps running in the container.**
  After the probe killed the `wslc` client by its PID, `sh` and the
  `sleep 777` it ran were still in `ps` 1, 5 and 15 s later.

**W7. Ports.** 🔬 `wslc run -p 18080:80` published the port on
**`127.0.0.1:18080` only** (the listener is a `dllhost` process). It
answered on `127.0.0.1` and `localhost`, and from the WSL distro on
`localhost`. It refused `[::1]` and another address of the machine. The
`Ports` field of the list reads `127.0.0.1:18080->80/tcp`.

**W8. Failures.** 🔬 (`W8-failures.log`) Every failure exits with code 1.
Most write a stable code after a localized label, such as
`Código de erro: WSLC_E_CONTAINER_NOT_FOUND`, `WSLC_E_SESSION_NOT_FOUND` or
`ERROR_SHARING_VIOLATION`; `inspect` of an unknown object and an unknown
`--format` write no code. The text follows the Windows UI language; `LANG`
and `LC_ALL` do not change it. An engine error is the Docker Engine's own
English text inside the localized line (`conflict: unable to remove
repository reference ... (must force)`). Not measured: WSL turned off,
because `wsl --shutdown` stops the operator's WSL peer daemon.

**W9. The engine inside the session (not in the plan).** 🔬 The session VM
runs a Docker Engine with `/var/run/docker.sock`, and it has `curl`,
`docker` and `dockerd`. `wslc system session run` runs a command there as
root, without a TTY, and passes standard input through.
`wslc system session run curl --unix-socket /var/run/docker.sock http://d/<path>`
reaches the whole Docker Engine API:

- `/version`, `/containers/json`, one-shot stats **as numbers**,
  `/images/<id>/history` and `/containers/<id>/changes`, each in about
  40 ms (median: list 38 ms, one-shot stats 41 ms);
- a streamed `/events` with `curl -N`, which **does** report image events
  (pull, untag, delete).

When the client of a streamed `session run` is killed, the `curl` in the VM
keeps running, as the `exec` shell does (W6). This path depends on how the
session VM is built today, which Microsoft does not document.

## D — Docker Desktop and the Docker Engine API

**D1. Endpoints.** 🔬 In Linux mode, `\\.\pipe\dockerDesktopLinuxEngine`,
`docker_engine`, `docker_engine_linux` and `dockerDesktopEngine` all lead to
the same engine (the same `info.ID`). `dockerDesktopWindowsEngine` exists
but answers **HTTP 500 with an empty body**: there is no engine behind it.
A pipe that does not exist fails to connect with OS error 2. Docker contexts:
`default` is `docker_engine`, `desktop-linux` is `dockerDesktopLinuxEngine`.

**D2. `bollard` on each engine.** 🔬 `bollard` 0.22 sends API version 1.57
by default. Docker 28.1.1 refuses it with HTTP 400 ("client version 1.57 is
too new. Maximum supported API version is 1.49"), and **so does `ping`**.
After `negotiate_version` (8 to 10 ms) the client uses 1.49, and `ping`,
`info`, the list (5 to 7 ms), one-shot stats (about 4 ms each), image
history and the event stream all work.

**D3. Windows containers.** Not measured. It needs Docker Desktop switched
to Windows mode, which stops the operator's Linux containers, and a Windows
base image of a few hundred MB. Both wait for the operator.

**D4. The `exec` process after its client dies.** 🔬 The same as W6 with
`docker exec -it`: the prompt came in 126 ms, the resize, Ctrl-C and
`exit 7` worked, and the shell **stayed in the container** after the client
was killed. The Docker Engine API has no call to stop an exec process.

**D5. Cost of a load sample.** 🔬 With 31 running containers on Docker
Desktop: the list took 100 to 120 ms, and 31 one-shot stats calls one after
the other took 132 to 156 ms. Ten full probe runs cost
`com.docker.backend` 281 ms of CPU. One-shot stats has no `precpu_stats`,
so a CPU percent needs two samples.

**D6. Discovery.** 🔬 Negotiation on an endpoint that answers took 8 to
10 ms; a missing pipe and the empty Windows pipe failed at once. Not
measured: an endpoint whose engine is starting or hangs, because that needs
Docker Desktop stopped.

**D7. Build cost.** 🔬 `bollard` adds 5 crates to the workspace's lock
file: `bollard`, `bollard-stubs`, `hyper-named-pipe`, `tokio-util` and
`utf_types`. In a clean release build, `bollard-stubs` took 10.8 s and
`bollard` 1.9 s, in parallel with other crates; the whole probe built in
34 s. `bollard-stubs` 1.57.0-rc.29.10.0 is a pre-release version.

## P — Podman in WSL

**P1.** 🔬 Podman 3.4.4 from Ubuntu 22.04 serves the compatible API 1.40.
It answered `/v1.44/_ping` with 200, so a client must negotiate from
`/version`, not from a refused ping. The list returns labels as a map and
`Created` as Unix seconds; a list call took 16 ms. In this WSL session:

- Podman warned that there is no systemd user session and used the
  `cgroupfs` cgroup manager. Its one-shot stats for one `sleep` container
  reported 104 PIDs and 56,505 s of CPU, which is not that container.
- Its event logger is `journald`, and the API's `/events` reported nothing
  while a container was removed.

**P2.** 🔬 After the package install, `podman.socket` is enabled but
inactive, and `/run/user/1000/podman/podman.sock` does not exist until
`systemctl --user start podman.socket` (or a new login) starts it.

## L — The load of the machine

**L1.** 🔬 On Windows, `GetSystemTimes` over 5 s gave 6.2 to 11.6 % CPU
while the "Processor Utility" counter that Task Manager shows gave 7.8 to
11.4 %. They measure different things: time spent, against work scaled by
the processor frequency. `GlobalMemoryStatusEx` matched CIM to 0.01 GB
(25.45 of 31.92 GB). A thousand `GetSystemTimes` calls from PowerShell took
148 ms, the PowerShell call cost included. The counter names are localized,
so a counter path in English does not exist on this machine.

Inside WSL, `/proc/stat` and `/proc/meminfo` describe **the WSL VM**:
8 CPUs and 15.6 GB, against 12 logical processors and 31.9 GB on Windows.

## B — Benchmark of one load sample

**B1.** 🔬 A load sample is what D14 takes every 5 s: list the running
containers, then take one one-shot stats sample of each. A release build of
the probe (`bench`) ran each read path for 60 s, one load sample every 5 s, with
10 and then 30 running `busybox` containers on each engine. The probe puts
itself in a job object, so its CPU includes every process it started, the
ended ones too. The CPU of the `wslc` session VM comes from its
`/proc/stat`, less an idle window of the same length (160 to 230 ms per
60 s). The WSL VM that runs Docker Desktop also runs the operator's WSL
peer; its idle noise (10 to 16 s per 60 s) is larger than the effect, so the
Docker engine's own cost is not given. Raw lines: `B1-bench.log`.

| Read path | Containers | Load sample (median) | Load sample (max) | CPU of the reader per load sample | CPU of the `wslc` VM per load sample |
| --- | --- | --- | --- | --- | --- |
| Docker Desktop through `bollard` | 10 | 90 ms | 94 ms | 5 ms | — |
| Docker Desktop through `bollard` | 30 | 216 ms | 236 ms | 12 ms | — |
| `wslc` CLI (`container list` + `stats --all`) | 10 | 2,120 ms | 2,135 ms | 87 ms | 84 ms |
| `wslc` CLI (`container list` + `stats --all`) | 30 | **6,112 ms** | 6,219 ms | 86 ms | 306 ms |
| session API, one `session run curl` per call | 10 | 385 ms | 461 ms | 336 ms | 153 ms |
| session API, one `session run curl` per call | 30 | 1,100 ms | 1,240 ms | **979 ms** | 468 ms |
| session API, one `session run sh` per load sample | 10 | 116 ms | 130 ms | 22 ms | 111 ms |
| session API, one `session run sh` per load sample | 30 | 240 ms | 263 ms | 55 ms | 325 ms |
| session API through one engine tunnel (`dial-stdio`) | 10 | 25 ms | 87 ms | 5 ms | 35 ms |
| session API through one engine tunnel (`dial-stdio`) | 30 | **70 ms** | 107 ms | **9 ms** | 153 ms |

- The engine tunnel is one long-lived `wslc system session run docker system
  dial-stdio` process. Its standard input and output carry HTTP/1.1 to the
  engine's socket, with one connection for every call. A `hyper` client
  over the child's pipes took 12 load samples with no error. When the client closed
  the pipes, no `dial-stdio` process was left in the VM.
- With the engine tunnel, a `wslc` engine costs the reader what Docker Desktop
  costs through its pipe: 9 to 12 ms of CPU per load sample with 30 containers,
  about 0.2 % of one core at one load sample every 5 s.
- What is left is the engine's own work to compute the stats: about 5 ms of
  VM CPU per container per load sample in the `wslc` VM (153 ms for 30), about
  3 % of one core at one load sample every 5 s. No read path removes it; only
  fewer samples do.
- One process per call is the most expensive path: about 1 s of CPU per
  load sample with 30 containers, a fifth of one core.
- The CLI's `stats --all` grows with the containers: 6.1 s with 30, longer
  than the 5 s between load samples.

**B2, busy containers.** 🔬 Measured on 2026-12-27 with the client of
`ralphy-containers` (its `tests/probe.rs`, a release build), alone on the
machine. It reads as the daemon does while a page shows the engines: the event
stream open, and one load sample every 5 s, 12 in 60 s. Each of the 30
`alpine` containers counted in a loop and wrote a file, 2 to 3 % of one core
each. The CPU is that of the job object of the probe, so its engine tunnels are
in it. Raw lines: `B2-1426-busy.log`.

| Engine | Containers in a load sample | Load sample | CPU in 60 s | Share of one core |
| --- | --- | --- | --- | --- |
| Docker Desktop, its pipe | 31 (one was there before) | 202 to 231 ms | 63 ms | 0.10 % |
| WSL containers, engine tunnels | 30 | 71 to 75 ms | 47 ms | 0.08 % |

- Both are far under the 1 % of D14. Busy containers cost the reader no more
  than idle ones: an answer has the same size.
- Windows counts CPU in steps of 15.6 ms, so these totals are 3 and 4 steps.
  They show that the budget holds, not which engine costs less.

## T — `bollard` through the engine tunnel

**T1 to T5.** 🔬 `bollard` 0.22 has `Docker::connect_with_custom_transport`,
which takes a function from a request to a `hyper` response. The probe gave
it a pooled `hyper-util` client whose connector opens one `dial-stdio`
engine tunnel for each connection (`.ralphy/spikes/containers-probe/src/tunnel.rs`
at the time of the spike; raw lines in `T1-bollard-tunnel.log` and
`T5-bench-bollard.log`).

- **T1, the calls.** `negotiate_version` chose API 1.44 in 44 to 69 ms (the
  first engine tunnel included). `ping`, `info`, the list, one-shot stats, image
  history, the diff and inspect all worked through the one tunnel. A warm
  call took under 1 ms. `inspect` gives the labels as a map, the Microsoft
  metadata label included.
- **T2, concurrency.** An event stream and a log follow, open together, took
  one tunnel each. Three load samples at the same time opened three more
  (5 tunnels in all); three load samples one after the other then reused them. The
  stream reported the events of a container made meanwhile. When the client
  was dropped, all 5 tunnels closed and none was left in the session.
- **T3, an engine tunnel that dies.** After the idle engine tunnel was killed inside the
  session, the next call opened a new tunnel and succeeded with no error.
  When an engine tunnel was killed under a log follow, the stream ended with
  "error reading a body from connection", and the next call opened a new
  tunnel and succeeded.
- **T4, idle tunnels.** With an idle timeout of 5 s and no pool timer, the
  idle tunnel was still open 8 s later; the pool dropped it at the next
  request. Opening a new tunnel made that request take 36 ms.
- **T5, cost.** With 30 containers, 60 s, one load sample every 5 s:
  `bollard` through the engine tunnel took 73 to 75 ms per load sample and
  7.8 and 22.1 ms of CPU per load sample in two runs; the bare engine tunnel
  (`hyper`, no `bollard`) took 74 ms and 5.2 ms. The job object counts CPU
  in steps of 15.6 ms, so these small totals vary between runs. The `wslc`
  VM spent 141 to 177 ms per load sample in each case, after the idle window
  is taken away.

## M — Measured on 2026-12-26, before the code

The same machine and versions. The probe (`m1426`) is kept out of the repo,
as the others are. Raw output: `M-1426-results.log`. Every container had the
label `ralphy.check=1426`; all of them, and the images pulled for them, are
removed.

**T6. Engine tunnels after the daemon is killed.** 🔬 The probe held an event
stream and one idle connection, so two marked tunnels (`env
RALPHY_ENGINE_TUNNEL=<id> docker system dial-stdio`).

- **None was left.** 1, 5 and 30 s after the probe was killed, the session had
  no `dial-stdio` process. The result is the same when the `wslc` clients are
  killed with the probe (a job object that ends its tree). `dial-stdio`
  probably ends because its input ends; the `curl` of W9 does not read its
  input.
- **The sweep works, but a kill gave it nothing to end.** To test it, the probe
  made two `dial-stdio` processes whose input the session itself keeps open.
  The sweep ended the one with another ID and kept the one with the current
  ID. It takes about 0.3 s: one `session run sh -c` with a fixed script that
  reads `/proc/<pid>/environ`, the current ID as its argument.
- The ID must be new at each daemon start. With an ID that stays the same, the
  sweep would keep the tunnels of the dead daemon. The sweep also ends the
  tunnels of a second live daemon of the same account, which opens a new one
  at its next call.

**T7. The pool's idle timer.** 🔬 With `pool_timer(TokioTimer)`, the pool closes
an idle tunnel with no later request, and no process is left in the session.
Five calls at the same time opened five tunnels.

| Idle time | Cap on idle connections | Kept after the calls | Last tunnel closed after |
| --- | --- | --- | --- |
| 5 s | 2 | 2 | 10.0 s |
| 15 s | 2 | 2 | 30.0 s |
| 15 s | 1 | 1 | 15.0 s |
| 15 s | 0 | 0 | at once |

- The timer looks once per idle time, so a tunnel closes between one and two
  idle times after its last use.
- The idle time must be longer than the 5 s between load samples. With 5 s,
  seven calls 5 s apart opened seven tunnels; with 15 s, they opened one.
- The values for the code: an idle time of 15 s and a cap of 2.

**D8. The cleanup of a shell.** 🔬 `exec -it -e RALPHY_SHELL=<token> <id> sh` in a
ConPTY, with `sleep 777` in the foreground and `nohup sleep 888` in the
background. `wslc exec` accepts `-e`. After the client was killed, all three
processes still ran. Then one API exec sent a hang-up to each process that
holds the token, and a kill 2 s later. The table gives the processes left, as
the engine's own `top` lists them. Docker and `wslc` gave the same numbers.

| Container | Exec as user 0 (the first form of D15) | Exec as the container's user | Exec as user 0, `Privileged` |
| --- | --- | --- | --- |
| `busybox`, root | 0 | 0 | 0 |
| `debian`, root | 0 | 0 | 0 |
| `debian`, user 1000 | **3** | 0 | 0 |
| `debian`, root, with a child that runs as user 1000 | **1** | **1** | 0 |

- **User 0 alone is not enough.** It cannot read the environment of a process
  of another user: `/proc/<pid>/environ` needs `CAP_SYS_PTRACE` for that, and
  an engine does not give it by default. The exec found no process and
  **ended with exit code 0**, so the failure is silent.
- With `"Privileged": true` on that one exec, nothing was left in any case. It
  is rejected: it runs the `sh` of an unknown image with full rights.
- The hang-up ended the shell and the foreground job. Only the `nohup` job
  needed the kill. No zombie process was left.
- The exec took 2.1 to 2.9 s, the wait of 2 s included.
- The probe had to start `docker.exe`: Docker Desktop puts a file named `docker`
  (a shell script) beside it, and `ralphy-pty` picked that file for the name
  `docker` (OS error 193).

**A container with no shell** (2026-12-27). 🔬 `alpine` without `/bin/sh`, and an
exec of `sh`:

| Engine | Exit code | Words |
| --- | --- | --- |
| Docker 28.1.1 | 127 | `OCI runtime exec failed: exec failed: unable to start container process: exec: "sh": executable file not found in $PATH: unknown` |
| `wslc` 3.0.5.0 | 126 | the same words |
| Podman 3.4.4 | 127 | ``Error: executable file `sh` not found in $PATH: No such file or directory: OCI runtime attempted to invoke a command that was not found`` |

The words come as output of the exec, not as an error of the API.

**D8, the ruled form.** 🔬 One exec with no `User` and no `Privileged`. It
follows the sessions of the processes that hold the token. Each container
also had two processes without the token: its PID 1 and a `sleep` from
another exec, both of the user the exec runs as. Docker and `wslc` gave the
same numbers.

| Container | Left | Printed by the script | Processes without the token |
| --- | --- | --- | --- |
| `busybox`, root | 0 | 0 | 2 of 2 kept |
| `debian`, root | 0 | 0 | 2 of 2 kept |
| `debian`, user 1000 | 0 | 0 | 2 of 2 kept |
| `debian`, root, with a child that runs as user 1000 | 0 | 0 | 2 of 2 kept |
| `debian`, root, with a `setsid` child that runs as user 1000 | **1** | **0** | 2 of 2 kept |

- The session finds the child of another user: root cannot read its
  environment, but reads its session in `/proc/<pid>/stat` and can kill it.
- The last row is the limit. The child left the session and changed its user,
  so the script does not see it, and its count of 0 is wrong.
- From the script, not measured: a process of another user also stays when no
  process with a readable token is left in its session, for example after the
  operator typed `exit`.
- The exec took 3.1 to 3.4 s: the wait of 2 s, and 1 s before the count.

The script, with the token as `$1`. The check of its tools was added after
the measurement (2026-12-27): in an image without `grep` the script found no
process and printed `left 0`. It does not change how a process is matched.

```sh
token=$1
for tool in cat grep sleep; do
  command -v "$tool" >/dev/null || { echo "no $tool"; exit 1; }
done
stat_of() { s=$(cat "$1/stat" 2>/dev/null); s=${s##*) }; set -- $s; state=$1; sid=$4; }
holds() { grep -qF "RALPHY_SHELL=$token" "$1/environ" 2>/dev/null; }
stat_of /proc/1; first=$sid; sids=" "
matches() {
  holds "$1" && return 0
  case "$sids" in *" $sid "*) return 0 ;; esac
  return 1
}
for p in /proc/[0-9]*; do
  holds "$p" || continue
  stat_of "$p"
  case "$sid" in ""|0|"$first") ;; *) sids="$sids$sid " ;; esac
  kill -HUP "${p#/proc/}" 2>/dev/null && echo "HUP ${p#/proc/}"
done
sleep 2
for p in /proc/[0-9]*; do
  stat_of "$p"
  [ -n "$sid" ] && [ "$state" != Z ] && matches "$p" || continue
  kill -KILL "${p#/proc/}" 2>/dev/null && echo "KILL ${p#/proc/}"
done
sleep 1
left=0
for p in /proc/[0-9]*; do
  stat_of "$p"
  [ -n "$sid" ] && [ "$state" != Z ] && matches "$p" && left=$((left+1))
done
echo "sessions$sids"; echo "left $left"
```

## E — The texts of an image history, measured on 2026-12-27

Docker Engine 28.1.1 on Docker Desktop, with the containerd image store. The
images were built from `alpine` with both builders, and the containers were
committed with `docker commit`; all values were made up. Every object had the
label `ralphy.check=1426` and is removed.

**E1. What a commit writes.** 🔬 `CreatedBy` is the `Cmd` of the container,
joined with spaces. The entrypoint is not in it.

| The container ran                                    | `CreatedBy`                          | `Cmd` of the new image                 |
| ---------------------------------------------------- | ------------------------------------ | -------------------------------------- |
| `echo --password=made-up`                            | `echo --password=made-up`            | the same words                         |
| `--entrypoint /bin/echo`, then `--password=made-up`  | `--password=made-up`                 | the same words, with the entrypoint    |
| `/bin/sh -c 'echo --password=made-up'`               | `/bin/sh -c echo --password=made-up` | the same three words                   |
| `sh -c 'echo --password=made-up'`                    | `sh -c echo --password=made-up`      | the same three words                   |
| nothing of its own                                   | `/bin/sh`, the `Cmd` of the image    | the same word                          |

The base was a BuildKit image or a classic one: the text was the same.

**E2. Can a commit be told from a `RUN` of the classic builder?** 🔬 Both
write `/bin/sh -c <command>`.

- The comment is empty for both. `docker commit -m` fills it, and nobody has to.
- The author is empty for both, unless `-a` is given.
- The size is 0 for a commit of a container that wrote nothing, and for a
  `RUN` that wrote nothing.
- The position says nothing: a build can go on from a committed image.
- **The `Cmd` of the image says it.** It is the text of a commit, until a later
  `CMD` or commit replaces it. `docker commit --change` can set another at once.
  A `RUN` never changes it. When the `Cmd` is another one, nothing in the
  history tells the two apart.

**E3. What the builders write.** 🔬

- BuildKit: every entry has the comment `buildkit.dockerfile.v0`. `ENV`, `ARG`
  and the others are in capitals with one space, also when the Dockerfile has
  `env` or a tab.
- The classic builder: every line but a `RUN` has `#(nop)` after the shell. The
  shell is that of the last `SHELL` line, and the `SHELL` line itself has the new
  one: `/bin/ash -e -c #(nop)  SHELL [/bin/ash -e -c]`.
- An entrypoint in the shell form is `ENTRYPOINT ["/bin/sh" "-c" "…"]` with both.
- `WORKDIR /srv/$W` and `USER $W` have the value of `W`.
- `COPY <<EOF /f` has the name of the text and not the text.
- Another tool writes what it wants: the first entry of `debian` is
  `# debian.sh --arch 'amd64' out/ …`.

## F — Start, stop and ports on real engines, measured on 2026-12-27

An end-to-end check on the three engines found what no fake engine showed. One
container answered on a published port (`nc`), and each row asked its port, its
engine and its own program. `wslc` 3.0.5, Podman 3.4.4.

**F1. Who tells the service of Windows.** 🔬 "Port" is a real connection from
Windows, "exec" is `wslc exec`, and "list" is `wslc list -a`.

| After | Port | exec | list | Engine |
| --- | --- | --- | --- | --- |
| `wslc run` | answers | works | Up, with the port | running |
| `wslc stop` | closed | refused | Exited | exited |
| `wslc start` | answers | works | Up, with the port | running |
| API stop | closed | refused | Exited | exited |
| API stop, then `wslc start` (24 of 24) | answers | works | Up, with the port | running |
| API restart, or API start | **closed** | **refused** | Up, with no port | running |
| then `wslc stop` (exit code 0) | closed | refused | Up | **running** |
| then `wslc start` | closed | refused | Up | exit code 1, `E_FAIL` |

- `wslc stop` keeps the container's own stop time, as the API does: 3.2 s for a
  program that ignores TERM, with `--stop-timeout 3`.
- 20 times, `wslc start` came right after the API stop of a program that ends
  at once: no start was lost.
- `wslc start` of a container that runs, and `wslc stop` of one that does not,
  end with exit code 0.
- A container that its restart policy starts again keeps its port and its exec.

**F2. The codes of `wslc start`.** 🔬 `WSAEADDRINUSE` for a port that a
container or a Windows program has; `WSLC_E_CONTAINER_NOT_FOUND`;
`E_INVALIDARG` for a program that is not in the image. All end with exit code 1,
and the text is UTF-8 in the language of Windows. The start takes about 0.25 s.

**F3. The label with the ports.** 🔬 `wslc run -p 127.0.0.1:50675:8080` gives
the engine the binding `0.0.0.0:20002`, and writes the label
`com.microsoft.wsl.container.metadata`:
`{"V1":{"Flags":0,"Image":"…","Ports":[{"BindingAddress":"127.0.0.1","ContainerPort":8080,"Family":2,"HostPort":50675,"Protocol":6,"VmPort":20002}],…}}`.
`Family` is 2 for IPv4 and 23 for IPv6, and `Protocol` is 6 for TCP and 17 for
UDP. `-p 8080` has `HostPort` 0, also while it runs, although `wslc list` shows
the port that Windows chose. `-p 50675:8080` binds `127.0.0.1`.

**F4. Restart of Podman.** 🔬 With a published port, `POST …/restart?t=10`
answered 500 with `rootlessport listen tcp 127.0.0.1:23417: bind: address
already in use` 8 of 8 times, and left the container stopped. A stop and then a
start worked 12 of 12 times.

**F5. A container made with `--rm`.** 🔬 Each one ran with a volume that has no
name (`-v /data`). "Gone" is the container and that volume. Docker 28.1.1,
`wslc` 3.0.5, Podman 3.4.4.

| Call | Docker | WSL containers | Podman |
| --- | --- | --- | --- |
| stop | gone | gone, by the API and by `wslc stop` | gone |
| kill | gone | gone | gone |
| restart of the engine | kept, running, with its volume | kept, by the API (its port is then dead, F1) | **gone**, 500 `container has already been removed` |
| stop, then start | not measured | **gone**, `WSLC_E_CONTAINER_NOT_FOUND` | not measured |
| restart whose start fails | **gone** | not measured | not measured |
| first start, on a port in use | **gone** | not measured | not measured |

- The container is gone at most 60 ms after the answer of the stop on Docker,
  and 10 ms on Podman, so a read after a stop finds no container.
- `HostConfig.AutoRemove` of the inspect answer says it on Docker and Podman,
  also as `false`. The engine of WSL containers says `false` for every container
  of `wslc run --rm`. The label of F3 has `Flags` 1 for `--rm`, also with `-it`
  or `-p`, and 0 without it. `wslc inspect` says nothing of it.

## G — Removal on real engines, measured on 2026-12-28

Docker 28.1.1 (image store of containerd), `wslc` 3.0.5 (its engine is 25.0.3
with `overlay2`) and Podman 3.4.4 (rootless). Every object had the label
`ralphy.check=1426`. No call had `force` or `v=1`, and no prune was made. The
exit code of a `wslc` command that failed was 1 each time.

### G1 — What a removal by the API leaves in `wslc`

| Object | Removed by the API | Removed by the `wslc` program |
| --- | --- | --- |
| Container | gone from `wslc list -a`; its name and its port can be used again | one that the API made cannot be removed: `WSL_E_INVALID_JSON` |
| Container that runs | 409 | `WSLC_E_CONTAINER_IS_RUNNING` |
| Network of `wslc` | gone from the list, but `wslc network create` with that name fails with `ERROR_ALREADY_EXISTS` until the session VM starts again | gone, and the name can be used again |
| Network that the API made | gone | "not found", with no error code |
| Network of a container that runs | 403 | `ERROR_SHARING_VIOLATION` |
| Volume | gone, and the name can be used again; the `.vhdx` file of a `vhd` volume stays on Windows until the next volume command of `wslc` | gone with its file, also when the API made it |
| Volume in use | 409 | `ERROR_SHARING_VIOLATION` |
| Image | gone, also from `wslc image list` | the same; with more than one tag `ERROR_SHARING_VIOLATION` |
| One that is not there | 404 | containers `WSLC_E_CONTAINER_NOT_FOUND`, images `WSLC_E_IMAGE_NOT_FOUND`, networks and volumes no error code |

So containers and images of WSL are removed by the API, and networks and volumes
by the program. The API removes a network only when the program ended with no
error code.

### G2 — The stop of a container made with `--rm`

The same on the three engines:

- The stop removes the container and the volume that the engine made for it. A
  named volume stays. So does a volume of 64 hex digits that the operator made
  and gave with `-v`.
- The volume stays when another container mounts it, also one that never ran.
- A container that never ran is not removed by a stop. A removal takes it, and
  its volume with no name stays.

### G3 — Images

| Case, with no force | Docker | `wslc` | Podman |
| --- | --- | --- | --- |
| By ID, with more than one tag | 409 | 409 | 500 |
| By a tag that is not the last | only the tag goes, also when a container uses the image | the same | the same |
| Used by a container, also a stopped one | 409 | 409 | 500 |
| Base of another image | the base goes, the other image stays | 409, after its tags can be gone | the base goes, the other image stays |
| Parent with no tag, of an image that goes, `noprune=true` | stays | stays | **goes** |
| The same without `noprune` | goes | goes | goes |

Podman ignores `noprune`. The field `ParentId` names the parent for `commit` and
the classic builder. Podman computes it for each image that was built on a local
one. The field is empty in all 16 images of the operator on Docker.

### G4 — A volume with no name

- Docker and `wslc` give it the label `com.docker.volume.anonymous`, also after
  `volume create` with no name. A volume whose name of 64 hex digits the operator
  chose has no label.
- A volume that the command of the container named is in `HostConfig.Binds` on
  Docker and in `HostConfig.Mounts` on `wslc`. One that the engine made is not.
- Podman has no label, and its `Binds` lists every volume. Only its own API says
  it: `Anonymous` in `/libpod/volumes/<name>/json`.
- A volume of a container that came by `--volumes-from` is not in `Binds`.
- A volume that a container mounts, also a stopped one, is refused with 409 on
  the three engines.

### G5 — Pods and containers that need others

- The infra container of a Podman pod is in the list of containers, with the
  labels of the pod; `IsInfra` of Podman's own API marks it. Its members name it
  in `NetworkMode`.
- The removal of a member leaves the other members and the pod. The removal of
  the infra container is refused with 500, but a **stop** of it works. So Ralphy
  must know it before the stop.
- A container that another one needs (`--network container:<id>`) is the same:
  the stop works and the removal is refused with 500.

### G6 — What no engine refuses

- **A network that only stopped containers use.** The three engines remove it, and
  the container cannot start after that (404 on Docker). Only the check of Ralphy
  right before the removal prevents it.
- **A tag that moved to another image** after the plan. A removal by a tag takes
  what the tag names at that time.
- Three removals of one container at the same time: one is 204, and the others
  are 409 on Docker and 404 on Podman.

### G7 — The verbs on the three engines

A daemon with a scratch store ran the verbs on check objects of each engine: a
container with a volume with no name, a named volume, a network and an image with
two tags; a project beside one with a longer name; a container made with `--rm`;
and the pull and the removal of `registry.k8s.io/pause:3.9`. After each verb, the
lists of the engine had lost exactly what `removed` named. Podman 3.4.4 did not
start a container on a new network ("CNI network not found"), so there the
containers with a network were created and did not run.

### G8 — What an engine finds when the exact name is gone

Two volumes, `ralphy-check-pfx_data` and `ralphy-check-pfx_data_backup`, and two removals
of the first one by the API.

| Engine | Second removal | The longer volume |
| --- | --- | --- |
| Podman 3.4.4 | **204** | **removed** |
| Docker 28.1.1 | 404 | stays |
| `wslc` 3.0.5, by the program and by the API | not found | stays |

- `GET /volumes/<name>/json` of Podman 3.4.4 is exact: 404 for the name that is gone. Only
  the removal looks for the start of a name, and it compares each character exactly: with
  `a_b` gone, a volume `A-B_x` stays.
- From the source, not measured: `libpod/boltdb_state.go` of 3.4.4 takes the only volume
  whose name has the text as its start. The SQLite state of 5.3 asks for `LIKE '<name>%'`,
  where `_` is any character and the case of an ASCII letter does not count.
- Podman says so itself: `podman volume rm` takes "the full name or a unique partial name"
  ([documentation](https://docs.podman.io/en/latest/markdown/podman-volume-rm.1.html)).
  [Issue 23943](https://github.com/podman-container-tools/podman/issues/23943) asks for an
  exact match and is open; [PR 24027](https://github.com/podman-container-tools/podman/pull/24027)
  was closed and not merged (read on 2026-12-28).
- A container by its full ID: the second removal is 404 on Podman. A network by its full
  ID: "not found" on Docker and `wslc`. The other object stays. From the source, not
  measured: the engines also look for a full ID among the names, so an object that is named
  with the ID of another one could be found. The 64 hex digits of an image are no valid
  name of a repository.

### G9 — Which containers need another one

- `Dependencies` in `/libpod/containers/<id>/json` of Podman lists the containers of the
  network, IPC, process, UTS, user and cgroup namespace, and those of `--requires` (all
  seven tried). The API of Docker that Podman serves gives the first five as
  `container:<id>`, and not the last two.
- Podman refuses to remove a container that another one needs, with 500 "has dependent
  containers", but stops it. Docker removes it with no word (network and process namespace).
- Docker writes the full ID in `NetworkMode` and `PidMode`, also when the command had the
  name.

### G10 — Who made an anonymous volume of Podman

- The times in Podman's own API have nanoseconds. A volume that Podman makes for a
  container is about 20 ms younger than the container.
- One that was given again, by its name of 64 hex digits or by `--volumes-from`, is older
  than the second container.
- A container made with `--rm` that was given such a volume by its name removes it at its
  stop. While another container mounts the volume, it stays.

### G11 — The time of the removal of a project

On Docker, with a debug build: 10 containers that run, each with an anonymous volume, and
one network, so 21 items.

| | Plan | Removal |
| --- | --- | --- |
| Every step reads all lists again, 8 runs | 0.12 to 0.31 s | 2.84 to 3.30 s |
| Every step reads what it decides on, 4 runs | 0.27 to 0.50 s | 1.88 to 2.23 s |

The plan takes longer because it also reads the history of each image once, to find the
images that are built on another one.

## What the results mean for ADR-0105

Confirmed:

- D3: negotiate before any other call; a ping before it fails on Docker
  28.1.1.
- D5: one engine has several pipe names; deduplicate by `info.ID`.
  Discovery is cheap (under 10 ms per endpoint).
- D14: a load sample every 5 s is cheap with the API: 30 containers cost the
  reader about 10 ms of CPU per load sample, through Docker Desktop's pipe or a
  engine tunnel (B1). The WSL peer's machine load is the VM's load, as the label
  already says.
- D19: a `wslc` published port answers on `127.0.0.1`, so "Open" works on
  the same machine.
- The D1 crate cost is small: 5 new crates.
- D2: `bollard` works through the engine tunnel with its custom transport
  (T1 to T5), so both backends share one API client.

To decide (an amendment of ADR-0105, in its own pull request):

1. **D15, the shell does not end with its tab.** On both backends the
   exec process outlives a killed client, and the API cannot stop it. The
   tab close must end the shell inside the container: for example, send
   `exit` and then end-of-input before the client is killed, and mark the
   shell's environment so that a second `exec` can find and stop what is
   left.
2. **D2 and D4, the `wslc` backend** (B1 measures the read paths). The CLI gives lists, inspect,
   container events, logs and exec, but its stats are text sampled over
   2 s, it reports no image events, its list labels cannot be split, and
   it has no history or diff. The engine inside the session gives the whole
   API through `session run`, faster and with numbers, but Microsoft does
   not document it. Choices: the CLI only (the origin view of slice 4 then
   has no rebuilt Dockerfile on `wslc`), or the CLI plus the session API
   for history, diff and image events, with the CLI as the fallback.
3. **D7, engine states.** A pipe that answers HTTP 500 with an empty body is
   "engine not running", not a failure. A missing pipe is "not installed".
   Podman with no event and wrong stats needs a "limited" state, or a
   re-read on a timer.
4. **D4, error text.** `wslc` errors are matched by their code
   (`WSLC_E_*`, `ERROR_*`) and the exit code, never by the localized text.
5. **D13, image events on `wslc`.** With the CLI only, the image list is
   read again when the view opens and after an image operation.
6. **D14, the CPU number** is time spent, and differs from Task Manager by a
   few points. The UI calls it "CPU" and does not claim to match Task
   Manager.

7. **D15, the cleanup exec** (D8, 2026-12-26). Decided: one exec as the
   shell's own user, with no extra privilege, that follows the sessions.
8. **D4, the sweep** (T6, 2026-12-26). Decided: it stays, once per daemon
   start, as a second protection, with a new marker ID at each start.

Open for the operator: D3 (Windows containers), the first call after the
session VM stops, and a current Podman release.
