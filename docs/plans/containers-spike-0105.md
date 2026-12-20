# Containers spike (ADR-0105, slice 0)

The plan of the spike that comes before the first slice of
[ADR-0105](../adr/0105-the-ade-shows-the-containers-of-each-host.md). It
answers the list "Not measured" of the ADR, WSL containers first: the
operator wants `wslc` in place of Docker Desktop on Windows, and slice 2
starts right after this spike.

The spike records **observations**. Decisions stay in ADR-0105; a result
that changes a decision becomes an amendment of the ADR, in its own pull
request.

## What the spike delivers

- `docs/research/containers-spike-0105.md`: one section per question below,
  each answer with an evidence marker (🔬 observed, 🔎 read from the binary
  or its files, 📖 documented only), the command or the probe, and the
  measured numbers.
- `docs/research/containers-spike-0105/`: the raw logs, with host names,
  user names, tokens and environment values replaced by `<redacted>`.
- A short list at the end of the research file: each decision of ADR-0105
  that the results confirm, change or leave open.

No product code. The probe program is not merged (see Method).

## Rules for the session

- **The operator's containers are not touched.** Before the first probe and
  after the last one, the spike saves the list of containers, images,
  volumes and networks of each engine (`--format json`), and the two lists
  must be equal except for the spike's own objects.
- **Every object the spike makes has a name that starts with
  `ralphy-spike-` and the label `ralphy.spike=0105`.** The cleanup removes
  them by that label, and the final list proves none is left.
- **WSL containers run in a named session** when `--session` allows it
  (`ralphy-spike-0105`), so the operator's default session is not changed.
  The probes that ask which session the daemon sees (W1) are the only ones
  that use the default session, and they add and remove one container only.
- **No engine mode is switched without the operator's yes.** If the Docker
  Desktop Windows engine does not answer while the Linux engine runs, the
  spike records that and asks before it switches modes, because a switch
  stops the operator's Linux containers.
- **No install without the operator's yes**: Podman in WSL, and a Windows
  container base image (`mcr.microsoft.com/windows/nanoserver:ltsc2022`,
  a few hundred MB).
- **No process is stopped by its name.** A probe stops only the processes it
  started, by their PID. The operator's own `ralphy` daemon runs on the same
  machine.
- Small images only: `busybox` and `alpine` for Linux.

## Method

- **Shell probes** (`wslc`, `docker`) run from PowerShell 7 and from Git Bash
  on Windows 11, with the output saved as raw logs. A latency is the median
  of 10 runs, with the minimum and the maximum.
- **One probe program in Rust**, on a branch `spike/0105-containers` that is
  not for merge (as `spike(#1229)` was). It is a crate outside the workspace
  under `spikes/containers-probe/`, with `bollard` 0.22 and a path dependency
  on `ralphy-pty`. It runs the Docker API probes and opens a ConPTY through
  `ralphy-pty`, the same code the ADE's consoles use. It prints one JSON line
  per observation.
- **Versions** are written at the top of the research file: Windows build,
  WSL, `wslc`, Docker Desktop, the Docker engines, `bollard`, and Podman if
  it is installed.

## Questions, in order

### W — WSL containers (first)

- **W1. Sessions.** Which session does a process of the operator's account
  see by default? Is a container that one process starts with `wslc run`
  seen by `wslc container list` from another process, in another console?
  From a process started by the daemon, which itself was started by the Run
  key or the tray? What does `wslc system session list` print, and with
  which fields? Does a named session (`--session`) start its own utility VM?
- **W2. Cost of a call.** How long do `wslc container list --format json`,
  `wslc stats --all --format json` and `wslc inspect` take: the first call
  after boot, the first call after the session is idle, and a warm call? Does
  each call start a VM or a process that stays? This decides whether a read
  every 5 s (ADR-0105 D14) is acceptable, or whether load is read only for
  the container on screen.
- **W3. JSON shapes.** The fields of `container list`, `inspect` (container
  and image), `stats`, `image list`, `volume list`, `network list` and
  `info` with `--format json`. Are labels there, including the compose
  labels? Are the IDs the full IDs? Are the times RFC 3339?
- **W4. Events.** Does `wslc events --format json` stay open? One line per
  event, and which fields and actions (create, start, stop, die, destroy,
  pull)? What happens to the stream when the session or its VM stops, and
  when the stream is started before any container exists?
- **W5. Logs.** `wslc logs -f --tail 500`: does follow stream new lines at
  once? What happens when the container stops?
- **W6. Shell.** `wslc exec -it <id> sh` inside a ConPTY opened by
  `ralphy-pty`: does the prompt come, does a resize reach the container
  (`stty size`), do Ctrl-C and `exit` behave? When the probe kills the
  `wslc` client by its PID, does the process that `exec` started keep
  running in the container?
- **W7. Ports.** Does a port that `wslc run -p 18080:80` publishes answer on
  `127.0.0.1:18080` of Windows? On `localhost`? From the WSL distro?
- **W8. Failures.** The exit code and the text of `wslc` when WSL is off,
  when the session does not exist, and for an unknown container ID.

### D — Docker Desktop and the Docker Engine API

- **D1. Both engines.** Do `dockerDesktopLinuxEngine` and
  `dockerDesktopWindowsEngine` both answer `/_ping` at the same time, or does
  one pipe exist with no engine behind it? Which engine does `docker_engine`
  lead to? What do the Docker contexts list?
- **D2. `bollard` on each engine.** `negotiate_version`, then the list,
  `/events`, logs follow, one-shot stats, image history, the container diff
  and `/info`, against each engine that answers. The API version each engine
  reports.
- **D3. Windows containers.** The stats fields, `exec -it … powershell` and
  `cmd` in a ConPTY, and whether a published port answers on `127.0.0.1`.
  This needs a Windows base image and maybe a mode switch: both wait for the
  operator's yes.
- **D4. The `exec` process after its client dies.** As W6, for `docker exec`.
- **D5. Cost of a sample cycle.** With 30 `busybox` containers that sleep:
  the time of 30 one-shot stats calls in sequence and in parallel, and the
  CPU the daemon side spends.
- **D6. Discovery.** The time to try every endpoint of ADR-0105 D5 when all
  answer, and when the engines are stopped (does `/_ping` wait the full
  2 s?).
- **D7. Build cost.** A clean build and an incremental build of the probe,
  with and without `bollard`, and the size of the release binary that
  `bollard` adds.

### P — Podman (optional, with the operator's yes)

- **P1.** Install Podman in the WSL distro, start its socket
  (`systemctl --user enable --now podman.socket`) and run D2 against it from
  inside WSL. Record the compatible API version and the events shape.
- **P2.** Whether the socket is on after `podman` is installed, or needs the
  user unit, as ADR-0105 D7 assumes.

### L — the load of the machine

- **L1.** `GetSystemTimes` and `GlobalMemoryStatusEx` from the probe: the cost
  of one call, and a CPU percent from two calls 5 s apart, compared with Task
  Manager. The same with `/proc/stat` and `/proc/meminfo` inside WSL.

## Cleanup

1. Remove every object with the label `ralphy.spike=0105` from each engine,
   and the `ralphy-spike-0105` WSL session.
2. Save the final lists and compare them with the first ones.
3. Remove Podman from WSL only if the operator asks.
4. Delete the `spike/0105-containers` branch when the research file is
   merged, unless the operator wants to keep it.

## Exit

The spike is done when each question has an answer marked 🔬, or a line
that says why it could not be measured on this machine. The research file
ends with the list of ADR-0105 decisions to confirm or amend. Slice 1 starts
after the operator reads it; slice 2 (`wslc`) starts right after, with W1 to
W8 as its facts.
