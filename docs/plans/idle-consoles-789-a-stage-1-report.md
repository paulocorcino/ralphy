# Stage 1 — Spike: a console tree in a Windows job, both means measured — Post-stage report

**Backlog items:** #789, ADR-0088 D3
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `docs/research/console-job-spike-2026-12.md` (new): method, Windows build
  10.0.26300.10251, `### Point 1` to `### Point 5` with `Launcher:` and
  `Own spawn:` lines, the 1 000 short children table, the choice.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`: a line
  in the header list of amendments, and `## Amendment 2026-12-17 — D3,
  decided` at the end (means, handshake, measures, link, compliance).
  `Status: proposed` unchanged.

The spike itself is in `target/spike-console-job/` (not committed).

## Gate results

- markdownlint-cli2 0.24.2 on both documents: 0 issues.
- typos on both documents: clean.
- No Rust code changed, so no cargo gate applies to the commit.

## Acceptance criteria audit

- C1.1 five `### Point` headings, each with a `Launcher:` line: yes.
- C1.2 the completion-port count for 1 000 children: yes (0 lost, 6 runs).
- C1.3 `## Amendment 2026-12-17 — D3, decided`: yes.
- C1.4 `Status: proposed`: yes.
- C1.5 only the note, the ADR and this report in the commit: yes.
- C1.6 markdownlint: pass.

Choice: **the launcher** passes all five points. Not `needs-replan`.

## Deviations from plan

- **The launcher's Ctrl+C call.** The plan says the launcher calls
  `SetConsoleCtrlHandler(None, TRUE)`. Measured: that flag is inherited by
  the agent, so an agent that only adds a handler (or has none) never sees
  Ctrl+C; the launcher fails point 3 that way. With a handler routine that
  returns `TRUE` it passes, identical to the own spawn. Stage 4 must use the
  routine. Agents that read raw input (real agent CLIs) get `0x03` as a byte
  either way.
- **Point 4 needs the daemon to run the refusal on the agent argv:**
  `PtySession::spawn(launcher.exe …)` does not look at the agent's command
  line. This matches the plan's `batch.rs` of stage 4.
- **Point 2 handshake:** the event is the only guard. `IsProcessInJob(self,
  NULL)` is true inside any outer job (the spike's shell ran in one), so the
  launcher cannot check it by itself. On a failed assignment the daemon
  should end the launcher through its process handle at once, instead of
  letting it wait 10 s and exit 125.

## Surprises / notes

- A process ended by kill-on-close reports exit code 0 (both means). Stage 5
  or 6 cannot use the exit code to tell an ended console from a clean exit.
- On this build, `SystemExtendedHandleInformation` gives zero kernel
  addresses to a process without `SeDebugPrivilege`. Point 1 is proved by
  the job-type handle count (0 in launcher and agent) and by kill-on-close
  ending the tree when the host's one handle closed.
- The own spawn needs `STARTF_USESTDHANDLES` with null handles, or the child
  writes to the host's standard handles.
- `ConPTY` with a cooked-mode agent: `0x03` raised `CTRL_C_EVENT`; the
  win32-input-mode Ctrl+C sequence did the same.
- 1 000 short children: 1 001 NEW and 1 001 EXIT messages, 0 lost, whether
  the port is read during the burst or after it ends.

## Noticed, not touched

- Whether the installed daemon inherits the "ignore Ctrl+C" flag from how it
  is started was not measured; if it does, consoles today pass it to their
  agents. The daemon can clear it at start with
  `SetConsoleCtrlHandler(NULL, FALSE)`.

## Tried and abandoned

- A raw `0x03` sent to a `BufRead` agent in cooked mode with the inherited
  flag set: no event and no byte; this was the host's own inherited flag, not
  the means. The measures were rerun with the host's flag cleared.
