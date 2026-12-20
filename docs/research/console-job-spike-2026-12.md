# Spike: a console tree in a Windows job, both means measured (2026-12-17)

This note measures the two Windows means of ADR-0088 D3 (amendment
2026-11-16) against its five points, and counts the completion-port
messages of a job under load. It decides which means the daemon builds.

## Method

- Windows build: `10.0.26300.10251` (Windows 11, `ver`).
- A throwaway cargo project under `target/spike-console-job/` (not
  committed): a host, a launcher, and an agent, built in the dev profile.
  The host uses `ralphy_pty::PtySession` for the launcher, and its own
  `CreatePseudoConsole` plus `CreateProcessW` for the own spawn, with
  `windows-sys` 0.101.
- The job, for both means: `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE |
  JOB_OBJECT_LIMIT_BREAKAWAY_OK` and a completion port.
- **Launcher (L):** the host makes the job and a named event, starts the
  launcher in a PTY through `PtySession::spawn`, opens the launcher's process
  with `PROCESS_SET_QUOTA | PROCESS_TERMINATE`, assigns it, closes that
  process handle, and sets the event. The launcher sets its Ctrl+C handling,
  waits on the event (10 s), starts the agent with `std::process::Command`,
  waits for it, and exits with its exit code (125 when it cannot go on).
- **Own spawn (J):** `CreatePseudoConsole`, then `CreateProcessW` with
  `EXTENDED_STARTUPINFO_PRESENT`, `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` and
  `PROC_THREAD_ATTRIBUTE_JOB_LIST`. No launcher. `STARTF_USESTDHANDLES` with
  null handles is needed: without it the child writes to the host's own
  standard handles, not to the pseudoconsole (measured).
- The agent is a small Rust program in three input modes: `raw` (console
  input mode without processed, line and echo input; reads bytes and
  reports `0x03`), `handler` (clears an inherited "ignore Ctrl+C" flag with
  `SetConsoleCtrlHandler(NULL, FALSE)`, then adds a handler), and `noclear`
  (adds a handler only). A `plain` agent has no handler and sleeps.
- No `handle.exe` on this machine. The handle survey reads
  `NtQuerySystemInformation(SystemExtendedHandleInformation)`. On this
  build, a process without `SeDebugPrivilege` gets the kernel object
  addresses as zero, so the survey can count the handles of the *job type*
  in each process, but cannot tell which job a handle names. The second
  proof of point 1 is the kill-on-close itself: the host closes its job
  handle and checks that every member ends.

## Results

### Point 1

No process but the host holds a handle to the job after the agent starts.

Launcher: pass. The launcher and the agent each hold 0 handles of the job
type; the host holds 1. When the host closed its one job handle, the
launcher and the agent ended within 64 ms. The launcher never receives a
job handle: it opens only the named event, by name, with `SYNCHRONIZE`.

Own spawn: pass. The agent holds 0 handles of the job type; the host
holds 1. When the host closed it, the agent ended within 64 ms.

Both: a process ended by kill-on-close reports exit code 0 (measured with
`GetExitCodeProcess` and with `PtySession::try_wait`). The exit code alone
does not tell a kill-on-close from a clean exit.

### Point 2

A failed assignment ends the launch. The failure was made on purpose.

Launcher: pass, with the handshake below. The host opened the launcher with
`PROCESS_TERMINATE` only, so `AssignProcessToJobObject` failed with
`ERROR_ACCESS_DENIED` (5). The host did not set the event; the launcher
waited 10 s, did not start the agent, and exited with 125. Two facts fix the
handshake:

- `IsProcessInJob(self, NULL)` is no guard: it returned true in the
  launcher after the failed assignment, because the host itself ran inside
  an outer job (the shell's), and its children inherit it. The daemon can
  run inside a job too.
- When the host set the event after a failed assignment (a host bug, made on
  purpose), the agent started outside the console's job.

So the event is the only guard: the daemon sets it only after
`AssignProcessToJobObject` returns success, and on a failure it ends the
launcher through the process handle it holds, without waiting the 10 s.

Own spawn: pass. With a job list that names an event handle instead of a
job, `CreateProcessW` failed with `ERROR_INVALID_HANDLE` (6), and no process
was created. The assignment and the creation are one call.

### Point 3

Ctrl+C written to the PTY reaches the agent, and the console lives.

Launcher: pass, when the launcher swallows Ctrl+C with a handler routine
that returns `TRUE`; fail with `SetConsoleCtrlHandler(NULL, TRUE)`. The
measures, with the host's own inherited flag cleared first:

| Agent | Launcher, `NULL` | Launcher, routine | Own spawn |
| --- | --- | --- | --- |
| `raw`: `0x03` read as a byte | yes | yes | yes |
| `noclear`: `CTRL_C_EVENT` handler runs | no | yes | yes |
| `plain`: agent ends on Ctrl+C | no | yes | yes |

`SetConsoleCtrlHandler(NULL, TRUE)` sets a flag that the agent inherits, so
an agent that only adds a handler never sees Ctrl+C. A handler routine is
not inherited. With it, the launcher stays alive on Ctrl+C, and the agent
behaves as under the own spawn. When the agent ends on Ctrl+C, the launcher
exits with the agent's code (`0xC000013A`), as a direct spawn would.

A raw `0x03` and the win32-input-mode form of Ctrl+C
(`ESC [67;46;3;1;8;1_`) gave the same results. Real agent CLIs read their
input raw, so they read `0x03` as a byte through either means.

The host inherits the same flag when its own parent had it, or started it
with `CREATE_NEW_PROCESS_GROUP` (here: the shell that started the spike).
With the flag set in the host, the `noclear` agent saw no Ctrl+C under any
means. This does not depend on the means. Whether the installed daemon
carries the flag was not measured; the daemon can clear it at start with
`SetConsoleCtrlHandler(NULL, FALSE)`, as the spike host did.

### Point 4

The batch refusal still runs on the agent's command line (a `.cmd` agent
with `R&D` as an argument).

Launcher: pass, when the daemon runs the refusal on the agent's program and
arguments itself. `PtySession::spawn(agent.cmd R&D)` is refused, but
`PtySession::spawn(launcher.exe … agent.cmd R&D)` starts: the program is an
`.exe`, so the refusal does not look at the agent's command line. The
refusal must be a function the daemon calls on the agent's argv before the
launch. Behind it, the launcher's `std::process::Command` quotes a batch
argument by its own rules: `R&D` reached the agent as `R&D`, and `50%` and
`a"b` reached it as text too.

Own spawn: pass. The host writes the command line itself, so the refusal
runs on the agent's argv as it does today.

### Point 5

The processes and the working set the means adds per console.

Launcher: one process per console. The spike launcher (dev build, Rust
`std` only) has a working set of 8.8 MiB and 1.5 MiB of private bytes,
measured with `K32GetProcessMemoryInfo` while the agent runs. Most of the
working set is shared image pages. The real launcher is the `ralphy`
binary (41 MiB on disk), so its private bytes are measured again when it is
built. The launch adds about 70 to 140 ms from spawn to a ready agent.

Own spawn: no process and no memory. The agent is the console's first
process. Both means have the one console host process (`OpenConsole` or
`conhost`) that every pseudoconsole has; it is not in the job.

## Completion-port messages with 1 000 short children

An agent in the job started 1 000 short children (each exits at once). The
host counted the port messages and compared them with the job's
`TotalProcesses`.

| Children started at once | Port read | Time | New | Exit | Lost |
| --- | --- | --- | --- | --- | --- |
| 50 | while they run | 4.8 s | 1001 | 1001 | 0 |
| 50 | while they run | 4.6 s | 1001 | 1001 | 0 |
| 50 | after they all ended | 4.4 s | 1001 | 1001 | 0 |
| 1 000 | while they run | 4.4 s | 1001 | 1001 | 0 |
| 1 000 | after they all ended | 4.4 s | 1001 | 1001 | 0 |
| 1 | while they run | 10.2 s | 1001 | 1001 | 0 |

The job lost no message in 6 000 children. The port queues the messages
when nobody reads it. Microsoft still does not guarantee them, so the
resync stays; 0 losses gives no reason to make it shorter than 60 s.

## Choice

The launcher. It passes all five points, with three rules for the build:

1. The launcher swallows Ctrl+C with a handler routine that returns `TRUE`,
   never `SetConsoleCtrlHandler(NULL, TRUE)`.
2. The daemon sets the event only after the assignment succeeds; on a
   failure it ends the launcher through its process handle.
3. The daemon runs the batch refusal on the agent's argv before the launch.
