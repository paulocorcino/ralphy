# Ralphy tells its own users that a new build exists: a fragment per pull request, a leaf crate that reads the releases, one outbound GET

Status: accepted (2026-09-08). Amended 2026-09-24: §10, the record and the
release page are two renderings. Amended 2026-09-28: §11, the ADE can ask
for the update. Amended 2026-10-14: §12, one command installs, removes and checks.
Amended 2026-12-17: §12, `uninstall` asks about the store in a terminal.
Amended 2026-12-29: §11, the update asks for no TOTP code, and it can be the
first step of an update of all hosts; §13, one hand-over for every computer.

Ralphy has users. They run the `v0.1.0-rcNN` pre-releases, which are cut every
few days while feedback is collected, and the project has no way to tell them a
newer build exists, no readable account of what changed, and no upgrade path
shorter than "find the Releases page, download an archive, unpack it, run
`ralphy install`". The upgrade latency that path imposes is what currently costs
the project its feedback: a fix ships and the person who reported the problem is
still on the build that has it.

Four facts constrain any design here, and each was measured rather than assumed.

**`GET /repos/paulocorcino/ralphy/releases/latest` returns 404.** Every tag
carries a hyphen, so the release workflow publishes it `--prerelease`, and the
GitHub API excludes pre-releases from `latest`. A watch that reads the obvious
endpoint is blind for as long as the project stays in release candidates, which
is a deliberate decision and not a transient state.

**`rc19` sorts below `rc9`.** `rc19` is a single alphanumeric pre-release
identifier, so semver compares it ASCII-wise; a correct comparator fed the
current tags would report rc9 as newer than rc19.

**The build embeds a string that is not a version.** `git describe --tags
--always --dirty` yields `v0.1.0-rc19-18-gb2cc208` on a working tree, and
without `--match 'v*'` a `ralphy/pre-run-*` tag can shadow the version tag
entirely. Anything that compares `RALPHY_VERSION` to a release tag by string
equality nags on every development build.

**The release notes are `--generate-notes`.** That folds the commit subjects,
and this repo's subjects are declarative sentences about the change — "a page
that comes back from a suspend reconnects its sockets" — not names of a
capability. The voice is deliberate and stays; it is simply not a changelog. No
commit-derived generator (git-cliff, release-please, semantic-release) repairs
that, because the input is wrong rather than the format.

This ADR decides how a change becomes an announcement, how a running Ralphy
learns of a newer one, and how the operator takes it. It **amends the
"only HTTP client" invariant** stated in `peer/client.rs` (§4) and adds a
release-communication obligation to every pull request (§1). ADR-0032 §10
(the daemon never imports the core) and ADR-0002 (the core/adapter seam) are
not reopened; §4 exists precisely to respect them.

## Decision

### 1. The unit of release communication is a fragment written in the pull request

> A pull request that changes what a user can see or do carries
> **`changelog.d/<n>.md`**: a `kind:` front-matter field drawn from a closed
> set — `feature`, `fix`, `breaking`, `security`, `internal` — and one or two
> sentences naming the capability in the user's terms.

The fragment is written when the change is written, by whoever wrote it, and it
is written in English like every other artifact (CLAUDE.md). It is the only
human-authored release text; everything downstream is derived from it.

**Rejected: generating the notes from commit subjects.** The subject names the
change; the fragment names the capability. "The virtual keyboard no longer
paints over the prompt" is an accurate commit and a useless release note,
because the reader does not know a virtual keyboard was ever in the way.

**Rejected: one shared `CHANGELOG.md` edited per pull request.** Two agents
working in parallel is this repo's normal state, and a single hot file is a
guaranteed conflict on every second branch. One file per pull request has no
conflict surface at all.

**Rejected: curating at tag time.** Reconstructing an account of twenty merges
from the log is work no one sustains past the third release, and it is performed
at the moment the author has forgotten the most.

### 2. The fold is an `xtask`, and `CHANGELOG.md` is machine-owned

`cargo run -p xtask -- changelog` folds the fragments into `CHANGELOG.md`, a
`notes.md` for the release body, and a `changelog.json` for the ADE. It
inherits the whole `refresh-seed` contract: out-of-band, never `build.rs`,
deterministic output so the diff is reviewable, and byte-identical on a no-op
run.

`changelog.d/` is human-owned and `CHANGELOG.md` is machine-owned. That is
ADR-0034 A3's one-owner-per-file rule, applied to a second pair of files rather
than invented here.

The same task carries `bump`: the release ritual today is fifteen hand-edited
`Cargo.toml` version lines plus `Cargo.lock`, with no script behind it, and a
cadence of one release every few days turns that into a recurring drift risk.

### 3. The discipline is a CI gate, and its path filter includes the UI assets

A pull-request-only job fails when a change touches the shipped surface and
carries no fragment. A `no-changelog` label, applied by the human who reviews
and merges, is the escape hatch — which fits the contribution rule already in
CLAUDE.md rather than adding a second authority.

The filter covers `crates/**/src`, **`crates/ralphy-daemon/assets/ui/`** and
**`assets/`** — the prompts, the plugin and the pricing floor, all of which are
embedded in the shipped binary. The second path is not an afterthought: 205 of the last 400 commits are scoped
`workbench` and land in the assets, so a source-only filter would let most
user-visible work through ungated and the gate would certify a discipline that
was not happening.

A machine-opened pull request cannot write a fragment, so the scheduled pricing
refresh carries the `no-changelog` label from its own workflow rather than being
red every week.

**Rejected: a documentation rule alone.** The instruction already exists in
prose; what is missing is the thing that reds a build. A convention nobody can
forget is a convention someone enforced.

### 4. `ralphy-release` is a leaf crate, not a new client inside the daemon

The daemon cannot ask the core: ADR-0032 §10 forbids the edge, so
`ralphy_core::github` — which shells to `gh` — is unreachable from it. And
`peer/client.rs` opens by declaring itself "the daemon's first — and only —
HTTP client", loopback-only, refusing any descriptor that advertises a routable
address.

So the release read lives in a new leaf crate, `ralphy-release`, shaped exactly
like `ralphy-pricing`: `ureq`, `serde`, a disk cache, an injectable URL, no edge
to the core, and therefore admissible under ADR-0032's leaf-crate exception. It
owns version identity, the releases fetch, and the cache. Its two callers are
real and distinct — `ralphy update` in the CLI and the watch in the daemon — so
it is a shared crate rather than an abstraction built for one.

**This amends the "only HTTP client" claim.** Loopback-only remains the rule for
peer traffic, which is what that invariant was written to protect; the release
read is a second, separately named, opt-outable seam, and the amendment is
recorded here so the next reader of `peer/client.rs` finds the exception rather
than a contradiction.

It costs no new dependency tree: `ureq` with rustls and webpki-roots is already
compiled into the daemon through `ralphy-pricing`. `ureq` is blocking, so the
daemon calls it under `spawn_blocking`, as `repos_route` already does for its
`git` spawns.

**Rejected: spawning `gh api` from the daemon.** It would make `gh` a
prerequisite for learning about an update, hand the answer back through a
channel that does not exist, and put the daemon in the business of running the
repo's tooling, which is `ralphy`'s job.

### 5. Version identity: a dotted candidate, a matched describe, and a build that is ahead

Tags become `v0.1.0-rc.N`. The dot makes the candidate number a numeric
pre-release identifier, which is what semver orders correctly; `rc19` as one
alphanumeric token is not. Both `build.rs` scripts pass `--match 'v*'`, so a
`ralphy/pre-run-*` tag can never be read as the version.

**The comparator normalizes both spellings, and it has to.** Changing the tag
format is not sufficient on its own — it is, on its own, worse. Semver compares
pre-release identifiers left to right, so `0.1.0-rc.20` is `rc` then `20` while
`0.1.0-rc19` is the single token `rc19`, and `"rc" < "rc19"`: the first dotted
tag would sort *below* every candidate it replaces, and every operator on rc19
would be told they were current forever. So the comparator splits a trailing
digit run out of each identifier before comparing — `rc19` and `rc.19` become
the same two identifiers — and both spellings then order by the number a human
reads. The alternative was to skip the transition by bumping the patch instead
(`v0.1.1-rc.1`), which orders correctly with no normalization, but it renames
the version being worked towards to buy an ordering property, and it leaves the
nineteen published tags still mutually misordered for anyone comparing them.

A build whose describe carries a commits-ahead suffix or `-dirty` is **ahead of**
the newest release, not behind it. It is never told to update.

**Rejected: comparing the embedded string to the latest tag for inequality.** It
nags on every development build and reads a rollback as an upgrade.

The comparator is `semver`, which is new to the workspace. Hand-rolled
pre-release ordering is precisely the code that rots, and fact three above is the
demonstration.

### 6. Staleness is a TTL over a timestamped envelope; there is no ETag

The cache is `ralphy-pricing`'s: a self-timestamped JSON document, a TTL check
with a clock-skew guard, an atomic temp-plus-rename write, and a fetch failure
that leaves the prior cache alone and returns without error. At four requests a
day an `If-None-Match` round-trip buys nothing measurable and adds a second
concept of staleness to a file that already has one.

**No network is not an error.** A failed fetch is silent — no banner, no log
noise the operator must dismiss, no degraded mode. The ADE simply shows
what it last knew.

### 7. Severity comes from the kind, not from the version delta

While the project is in release candidates there is no minor-versus-patch signal
to read, so the `kind` recorded in §1 is the only severity the system has. It
decides all three surfaces:

- fixes only — a quiet dot on the account puck;
- a feature — a badge and the "What's new" panel;
- breaking or security — a banner that persists until dismissed.

It also decides the announcement: `--discussion-category Announcements` is passed
**only** when the release carries a `feature`, `breaking` or `security`
fragment. At a cadence of one release every few days, announcing every one of
them trains the audience to ignore all of them; every release still lands in the
changelog.

The gap the ADE reports is the **whole list from the installed version to
the newest**, not the newest release alone. At this cadence the typical user is
three or four versions behind, and a panel that shows only the last one hides the
reason to upgrade.

### 8. The update replaces the binary, and the daemon is restarted

`ralphy update` resolves the newest release for its channel, maps the host to the
published target name, downloads the archive, **verifies it against the published
`.sha256`**, unpacks it, and replaces the running binary by rename-then-replace —
a running image on Windows cannot be deleted but can be renamed.

It carries a **channel** (`rc` or `stable`), defaulting to `rc` today, so the
first minor release changes a default instead of stranding the users who want the
candidates.

Replacing the file is not enough: the resident daemon keeps executing the image
it started with. So the daemon writes a pid file into its store, and `ralphy
daemon restart` reads it, kills the tree, and spawns the new binary detached —
the two halves of which already exist as `kill_tree_by_pid` and `spawn_detached`.
Without this the update is a file swap the operator cannot observe.

**Rejected: downloading and instructing.** A half-path is friction that cancels
the benefit; the checksum the release already publishes is what makes the full
path defensible.

**Rejected: unattended update.** Nothing here replaces a binary without the
operator asking for it, in a product whose whole posture is that the operator
decides.

**The restart asks before it ends open consoles.** Every console is a child of the daemon,
so the restart ends them and stops their agents. `ralphy update` (before the download)
and `ralphy daemon restart` list the open consoles and ask. `--yes` skips the question.
Without a terminal and without `--yes` they stop with an error. `update --check` and the
ADE hand-over never ask: the first changes nothing, and the page already warned.

### 9. What this does not build

No telemetry, of any kind, in any direction. Stated exactly, because this is the
clause that has to survive contact with the README's "nothing is uploaded
anywhere": the watch is an unauthenticated `GET` whose entire outbound content is
the page size (`?per_page=10`), a static `User-Agent: ralphy` that GitHub refuses
the request without, and an `Accept` header. No body, no credential, no cookie,
and nothing that distinguishes one installation from another — not a version, not
an operating system, not an identifier of any kind. No unattended or background update. No in-app feedback form.
No chat platform — announcements ride GitHub Discussions, which is searchable,
needs no moderation rota, and does not read as abandoned when it is quiet. No
notification channel outside the ADE (no email, no Telegram release card).
No back-written changelog for the nineteen candidates already published: the
record starts where the discipline starts.

### 10. The record and the release page are two renderings of one fragment set (amended 2026-09-24)

rc.25 was the first release built around one large feature. The fold rendered 25
entries into its release body: seven of the ten under New were one feature
(notes), and about half of the Fixed ones were fixes to it. Nobody had ever used
that feature, so for a reader those fixes were just the work of shipping it. The
body was rewritten by hand after publishing. That rewrite used `### ✨ New` and
`**bold**`, which the daemon's `parse_body` does not read. As a result, the
ADE graded rc.25 as fixes-only and printed the asterisks.

So one fragment set is rendered twice, for two readers:

- **`CHANGELOG.md` is the record.** It is technical: every entry, its full prose,
  and the same headings as before.
- **The release body is the page.** The What's new panel reads it too, through
  `parse_body`. It has one line per capability and emoji headings
  (`✨ New`, `🐛 Fixed`, `⚠️ Breaking`, `🔒 Security`).

The fragment has two optional front-matter fields:

- **`topic:`** is a slug shared by every fragment of one capability. The page
  renders a topic as one bullet. A `fix` whose topic matches a `feature` in the
  same release is left off the page, because it fixes something no user had
  yet. It stays in the record. `breaking` and `security` are never dropped.
  Amended 2026-09-30: the author writes such a fix as `kind: internal`, so it
  is left out of the record too. The topic filter stays as a safety net.
- **`headline:`** is the page's line: a short phrase, and `**bold**` is allowed.
  If it is missing, the page uses the prose's first sentence. A missing headline
  is not an error, because the fold runs on a tag whose artifacts are already
  built.

**Length is a gate.** A fragment's prose is capped at 280 characters and a
headline at 100. §1 already asked for one or two sentences, and rc.25 averaged
twice that, with one entry at 836. The cap is enforced in `parse_fragment`, so
`changelog --check` turns CI red on an over-long fragment.
Amended 2026-09-30: the prose cap is 140, one line. At 280 the record's median
entry was 196 characters, and common changelog practice is one line per change.

`parse_body` accepts a heading with leading symbols (it reads `### ✨ New` as
`new`), and it removes the `**` markers from a highlight. That keeps the page
and the panel's reader in step.

**Rejected: a second prose field for the page, required on every fragment.**
Most fixes are already one short sentence, and making the author write it twice
teaches them to copy it.

### 11. The ADE can ask for the update, and the daemon hands over instead of being killed (amended 2026-09-28)

Until now the What's new panel showed `ralphy update` with a Copy button and told
the operator to run it in a terminal outside the ADE. That instruction was
right, for a reason that is easy to miss: a `ralphy update` typed in an ADE
console stops the daemon, and the console is part of the daemon's process tree.
On Windows `kill_tree_by_pid` walks every descendant by parent-PID, so the update
ends its own process between killing the old daemon and starting the new one.
The operator is then left with no daemon.

The panel now has an **Update now** button. The flow is a hand-over in five
steps:

1. `POST /api/release/update` starts `ralphy update --handoff <daemon pid>` as a
   child of the daemon, through the same spawner the verbs use (ADR-0036 §2). Its
   output is appended to `update.log` in the daemon store.
2. The child downloads, verifies and replaces the binary exactly as §8 does. The
   daemon is still running during this phase, so the panel can show progress.
3. The child writes one line to its output to say the new binary is in place.
   The daemon reads that line and **shuts down by itself**, through the shutdown
   channel `serve` already has. Nothing kills a process tree.
4. The child waits until the old daemon's pid is gone, then starts the new binary
   with the recorded arguments, the same way `ralphy daemon restart` does.
5. The child waits for the new daemon to write its pid file. `serve` writes that
   file only after the listener is bound, so a new pid in the file means the new
   daemon is ready. The page then reconnects, as it does after any restart.

**If the new daemon does not come up, the child rolls back.** When no new pid is
recorded within 30 seconds, the child puts the parked `.old` binary back and
starts it. The operator then sees the old version again, and `update.log` says
why. Without this step a failed start leaves a page that cannot connect and
cannot show the error. *Amended 2026-12-29:* §13 says when the new daemon is
healthy, and what going back restores.

**A clean exit is required, not only preferred.** The systemd unit has
`Restart=on-failure` and the Windows logon task starts the daemon at logon. A
clean exit starts neither of them, so the child's new daemon is the only one.

**The button costs a fresh factor.** The route uses the same step-up as the
Security operations: when a TOTP seed is armed, the request must carry the
current code, with the login's anti-replay and throttle. A session cookie alone
is not enough, because the ADE is reached through tunnels and from phones,
and one click would otherwise end every console from any device. A machine
client that authenticates with a bearer token is refused: the update is an
operator action, not an automation.

*Amended 2026-12-29:* the button asks for no TOTP code. The code protected
little: a signed-in session can open a console and run `ralphy update` there,
and `ralphy host install` never asked for one. The update installs only a
published release that passed its checksum, so it does not lower the security of
the daemon, and the other Security operations keep their fresh factor. What
protects the operator from a click by mistake is the confirmation below. A
machine client is still refused.

**The confirmation names the cost.** Every ADE console ends when the
daemon ends, because each one is a child of the daemon's pseudo-terminal. The
dialog lists the live consoles before the operator confirms. A run started by
the daemon keeps running, because the dispatcher already detaches it.

**The button is offered only where it can work.** It is hidden for a build that
is ahead of its tag (§5), because such a build has nothing to take, and because
it usually runs from a build directory that `ralphy update` must not overwrite.
It updates this daemon only. A peer daemon, for example the one in WSL, has its
own binary and its own button.

*Amended 2026-12-29:* **Update all** in the Hosts dialog updates this computer
first, through this same hand-over, and then the hosts reached over SSH. The new
daemon continues the job (ADR-0067, amendment of 2026-12-29, V8 and V9). When
this daemon cannot update from the ADE, for example under systemd, Update all
covers the hosts only.

**Under systemd the button is not offered.** When a service's main process
exits, systemd ends every process left in the unit's cgroup (the default
`KillMode=control-group`), and the child is in that cgroup. The daemon knows it
runs as a service because systemd sets `INVOCATION_ID`. The panel then shows
only the command, as before. The Windows autostart (a `Run` value started
through PowerShell) uses no job object, and launchd ends only the job's process
group, which the child has left. So the hand-over works there.

**On Windows the update then takes the WSL peers too.** After the new Windows
daemon has recorded its pid, the child updates each peer whose descriptor
carries a `nudge` (only a daemon inside WSL announces one). For each, it asks
the distro for the unit's `ExecStart` path, because `wsl.exe -e` starts no
login shell and `ralphy` may not be on its `PATH`. Then it runs
`wsl.exe -d <distro> -e <path> update --force` and appends the output to
`update.log`. The order matters: a peer that fails to update never leaves the
Windows host without a daemon. The child is a Windows process, so it is outside
the peer daemon's process tree and its cgroup. The confirmation names these
peers before the operator confirms. A peer whose descriptor was rejected (for
example an older peer protocol) is not updated; `ralphy update` inside WSL
still works for it.

**`ralphy update` restarts a systemd daemon through systemd.** When the pid
the store records is the `MainPID` of `ralphy-daemon.service`, the restart is
`systemctl --user restart ralphy-daemon.service`, not a kill and a spawn. A
kill looks like a crash to `Restart=on-failure`, so systemd would start a
second daemon, and the two would compete for the port. `ralphy daemon restart`
uses the same rule.

§8's rule is unchanged: nothing replaces a binary unless the operator asks. The
button is the operator asking. §9 still holds: there is no
unattended or background update.

**The update does not change what an antivirus sees.** `ralphy update` in a
terminal already downloads a binary, replaces its own image and starts a
process with no window. The hand-over adds one signal: a process that listens
on the network starts the replacement. It also removes one: no process tree is
killed. The archive is verified in memory and nothing is executed from a
temporary directory. No shell or script sits between the processes. The factor
that decides whether an antivirus trusts this binary is a code signature, and
the release does not sign its binaries today. Signing (Authenticode on Windows,
signing and notarization on macOS) is separate work in the release workflow.
The button does not depend on it.

**Rejected: the daemon runs the update in its own process.** The update code
lives in `ralphy-cli`, which depends on `ralphy-daemon`; the daemon cannot import
it without a cycle, and ADR-0036 keeps the daemon a launcher of `ralphy`
subcommands. Also, a process cannot replace itself and start again as the same
process on Windows.

**Rejected: the child kills the daemon's tree, as `ralphy daemon restart` does.**
The child is in that tree, so it would end itself (the reason for this section).

**Rejected: a double spawn, so that the child's parent is gone before the kill.**
It escapes the walk only because the walk finds live parents, which is an
implementation detail of `kill_tree_by_pid`. A daemon that exits by itself
depends on nothing like that.

### 12. One command installs Ralphy, one command removes it, and one command checks the machine (amended 2026-10-14)

The path to a first install is still "find the Releases page, download an
archive, unpack it, run `ralphy install`". Other tools give one line per
platform. Ralphy also teaches only how to install: nothing removes the
binary, the `PATH` line, the autostart and the store together.

**The install scripts.** Two scripts live in `assets/install/`:
`install.sh` for Linux and macOS, `install.ps1` for Windows. The README
gives one line for each:

```sh
curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | sh
irm https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.ps1 | iex
```

A script does only what a person does by hand today:

1. It reads the operating system and the processor, and maps them to a
   release target. A target with no archive stops the script with a
   message that names the target.
2. It reads the newest release from the API that `ralphy-release` reads,
   on the `rc` channel while every release is a candidate. `RALPHY_VERSION`
   picks a tag instead.
3. It downloads the archive and its `.sha256`, and stops when the hash does
   not match.
4. It unpacks the archive into a temporary folder and runs `ralphy install`
   from there. The `PATH` rules stay in the binary; the script copies none
   of them.
5. With `RALPHY_DAEMON=1` (`-Daemon` in PowerShell) it also runs
   `ralphy daemon install`. Without it, the script ends with a line that
   says how to do that. A script piped from the web does not register a
   process that starts at login unless the operator asks.
6. It ends with `ralphy doctor`, whose result is shown and never stops the
   install.

The scripts are served from `main`, not from a release. GitHub's
`releases/latest` URL skips pre-releases, and every release is a candidate.
Upgrades are `ralphy update` (§8); the script has no version logic beyond
step 2, and running it again repairs an install.

**Root and administrator.** Nothing in the install needs root or an
administrator: the binary, the `PATH` and the autostart are all per user.
When a script runs as root (UID 0) or in an elevated PowerShell, it warns
that the binary, the `PATH` and the daemon go to that account, and asks
"Continue anyway? [y/N]". `sh` reads the answer from `/dev/tty`, because
its standard input is the script itself. The default is no. With no
terminal (a Dockerfile, CI) there is nobody to ask, so the script stops
unless `RALPHY_ALLOW_ROOT=1` is set; the variable also skips the question.
On Windows, an elevated script registers the daemon's autostart but does
not start the daemon: it starts without elevation at the next sign-in. The
binary itself never asks and never refuses: `ralphy install` and
`ralphy daemon install` run as root print a warning on stderr and go on.
`ralphy host add` and `ralphy host install` run these commands over ssh with
no terminal, and their host check already warns about root (ADR-0067); a
question in the binary would break them.
An accepted exception (2026-10-15): over OpenSSH, a Windows account in the
Administrators group always gets an elevated token. There `daemon install`
does not start the daemon, but `ralphy host add` then runs `daemon restart`,
which starts it elevated. `host add` needs a running daemon to pair with, and
refusing these accounts would block hosts that work today, so this is kept;
the host check already says when the user is an administrator.

**`ralphy daemon install` starts the daemon the first time.** Until now it
only registered the autostart, so on Linux and Windows nothing ran until the
next sign-in; on macOS `RunAtLoad` already started it. When the autostart
was not registered before, the command now also starts the daemon:
`systemctl --user enable --now` on Linux, and on Windows the command line
written to the `Run` key, started detached and outside the caller's job
object. When the autostart was already registered, the command only writes
the registration again, as before: `ralphy host install` runs it on a host
whose daemon the operator may have stopped on purpose, and it must stay
stopped. On macOS this means a loaded agent whose plist did not change is
not loaded again, because `launchctl bootstrap` runs it at once
(`RunAtLoad`); a changed plist is loaded again, and that starts it. The
first start waits until the daemon answers on the default port and has
written its pid file, so the `daemon restart` that `host add` runs next
finds it. When a daemon already answers, nothing is started. No flag is
added, because `ralphy host add` runs the `ralphy` already on the host, which
can be older than the flag.

**Lingering has one rule.** On Linux, a user's systemd services stop when
the user's last session ends, unless lingering is on. `ralphy host add`
already turns it on and, when that fails, says to use `sudo`. `ralphy
daemon install` does not turn it on: `host add` runs it as its own step.
`ralphy doctor` reports it with the same text as the host check, from the
same function. An install script asked for the daemon on a Linux host with
no graphical session tries `loginctl enable-linger` and, when that fails,
says to use `sudo`, as `host add` does.

**`ralphy uninstall`.** It undoes what the installs did, in this order: it
stops the daemon and removes its autostart; it removes the binary that
`ralphy install` linked and the copy that `ralphy host install` put in
`~/.ralphy/bin`; it removes the `PATH` block that carries the
`ralphy install` marker, and the folder it added to the Windows user
`Path`. It keeps the store (`~/.ralphy`, or `RALPHY_DAEMON_DIR`) and says
where it is. `--purge` also deletes the store, after it shows the path and
its size and asks; `--yes` skips the question. Nothing outside the store is
touched: the `.ralphy/` folder of each project and the labels on GitHub
belong to those repositories, and the command ends by saying so.

*Amended 2026-12-17:* in a terminal, `uninstall` asks whether to delete the
store, with no as the answer when nothing is typed; without a terminal it
keeps the store unless `--purge --yes` is given. It also removes the
launcher beside the binary (`ralphyw.exe` on Windows). The Windows user
`Path` has no marker, so `install` writes the folder it added to
`<store>/path-entry`, and `uninstall` takes out only that folder: rustup
puts `~/.cargo/bin` there, and the default install folder is that one.

*Amended 2026-12-20:* it also ends the running tray, before it stops the
daemon (ADR-0097 D24).

**`ralphy doctor`.** It checks that this machine has the tools Ralphy calls:
git, `gh` signed in, python, and at least one agent CLI, plus lingering on
Linux. It prints one line per tool with the version it found, or what is
missing and how to fix it, and exits non-zero when a required tool is
missing. It checks the machine only; the checks of a repository (a GitHub
remote, the labels) stay in `ralphy init`, which runs `doctor`'s checks
first. A tool is checked for presence only. A minimum version is added for
one tool only after a measured failure, with that failure in a comment.
`doctor` owns the list of tools for every computer. A host in the fleet runs
the same runs, so it needs the same tools: when Ralphy answers on a host,
`ralphy host add` runs `ralphy doctor --json` there and shows each line as a
host check that warns and does not block. The shell probe of ADR-0067 stays
for a host with no Ralphy yet, or with a Ralphy older than `doctor`; it
checks only git and `gh`, and says that the full check runs after the
install.

**Linux on ARM64.** The release builds `aarch64-unknown-linux-musl` as
`linux-arm64`, and `target_for` maps it. This serves the install script,
`ralphy update` and `ralphy host install`, which today refuses an ARM64
Linux host.

**Rejected: the scripts as release assets.** `releases/latest/download/…`
returns 404 while every release is a pre-release. A URL with the tag in it
would change with each release, and a README cannot follow it.

**Rejected: a question in the binary as root.** See above: the ssh flows
have no terminal.

**Rejected: the script installs git, gh and python.** Each platform has its
own package manager, and the operator may want another version. `doctor`
says what is missing.

**Not decided here: Homebrew.** A tap needs a second repository and a token
that can write to it. It is a later phase.

### 13. One hand-over changes the binary of every computer (amended 2026-12-29)

A Ralphy is updated in four ways: `ralphy update` in a terminal, the button of
§11, the WSL peer after it, and a host over SSH (ADR-0067, amendment of
2026-12-29). They differ in who may start them, which version they take and how
the bytes travel. After that they do one thing, and today the code does it in
more than one way. This section is that one rule. It lives in
`crates/ralphy-cli/src/update/`, and each way is an entry point to it.

**The steps.** The binary is already verified, and the consent is already given.

1. Write the **update record** in the store: the version to expect, the path of
   the program that runs now, its arguments, its autostart entry, and the pid of
   this process.
2. Put the new binary in place and keep the old one.
3. Stop the daemon by its own rule: the clean stop of §11, or systemd or launchd
   when they own it. Then start the new one.
4. Wait until the new daemon is healthy, or go back.
5. Write the result in the update record.

**One update at a time.** The process that does the hand-over holds a lock on a
file of the store from step 1 to step 5. A second one ends with that reason, and
does not touch the record or the binary. Two at once could leave a computer with
no binary and no daemon.

**The binary is never half there.** The new one is copied beside the old one
first, and then takes its name.

**Healthy has one meaning.** The daemon answers `GET /api/about` with the
expected version within 60 seconds. A recorded pid is not enough, which corrects
step 5 of §11: `serve` writes its pid before it prepares the login, so a daemon
that failed after that counted as a success, and its old binary was deleted.

**Going back restores what ran before.** The old binary starts again from the
path in the record, and the autostart entry goes back to its value. This matters
on a host whose daemon ran from a development checkout: there, the folder of the
new binary holds no old one. The three parts are the binary, the daemon and the
entry, in that order, and a part that fails does not stop the next one: the
worst end is a computer with no daemon. The result says that the previous
version runs only after that daemon answered.

**Nothing that an older build cannot read is written before the update is
confirmed.** Going back is safe only while the old binary can read the store. An
older Ralphy cannot read a sealed secret (ADR-0109), and that is the first case.
So a daemon that starts and finds an update record with no result delays every
such write until the result says that it is healthy. When the process of the
record ended with no result, nobody will go back any more, and the daemon
continues too. A later change to the store that an older build cannot read
follows this rule.

**The new binary does the hand-over**, not the old one, so the rule of the
version that is installed applies. On a host over SSH this holds from the first
update, because the prepared binary does it. A build that is already published
does its own hand-over: an update of this computer or of a WSL peer *from*
rc.51 or older has no update record, so its new daemon seals at its first start,
and going back from there means signing in and pairing again.

**It does not depend on who started it.** The hand-over continues when the page,
the SSH session or the daemon that started it ends. Under systemd it runs outside
the unit of the daemon.

**The consent is asked once, by the entry point.** Each entry point asks before
the hand-over, or was already asked, and the restart then gets `--yes`.
`daemon restart` and `ralphy update` refuse to end open consoles when there is
no terminal and no `--yes`. These callers have no terminal and did not pass it, so
an open console stopped them half-way: the WSL peer update, `host install`, `host
add` and `host remove --rotate-token`. The refusal was reproduced on 2026-12-29.
Since then each host command asks before its first change on the host, and the
WSL peer update passes the agreement that the ADE already asked for.

**Rejected: a number for the format of the store.** Each build would carry a
level, and the old binary would come back only when it can read the level of the
store. Every host on rc.51 or older would then have no safe way back at its next
update. The delay above keeps the way back for all of them, with no number to
maintain.

**Rejected: a copy of the store before the update.** A copy made before the
first sealing keeps the secrets in clear, which ADR-0109 rejects.

**A new daemon that ends at its start is not waited for.** The 60 seconds are for
a daemon that is slow. When the process that the hand-over started has ended,
the old binary comes back at once.

**Measured on 2026-12-29.** On macOS 12.7.6, a process in its own session
outlives an SSH session that closes and one that is cut; a plain background
process ends when a connection with a terminal is cut. On Linux with systemd 249,
a child of the unit of the daemon ends with the unit, in its own session too, and
a process that `systemd-run --user` starts does not. `cmd.exe` runs a file whose
name ends in `.part`.

**Not measured yet:** a process that outlives its SSH session on Windows under
OpenSSH, and on Linux when logind ends the processes of a session; going back on
macOS; and whether 60 seconds is enough for a slow computer.

## Consequences

- **Every pull request that touches the shipped surface gains one file.** That is
  the cost, and it is paid by the author who has the context, at the moment they
  have it. The gate makes it non-optional; the label makes it escapable by a
  human, never by an agent.
- **The workspace gains one crate and one comparison dependency.**
  `ralphy-release` has two real callers before it exists, and `semver` replaces
  the hand-rolled ordering that fact three shows is already wrong. `ureq` in the
  daemon adds no compiled tree.
- **The daemon makes an outbound request for the first time.** It is named,
  documented, TTL-cached, silent on failure, and switched off by a marker file in
  the daemon store — the shape `daemon-require-login` already established. The
  claim in `peer/client.rs` is now an amended invariant, not an absolute.
- **`/api/release` is a new route, and `/api/about` is untouched.** `about_route`
  is a stateless handler with no arguments; giving it state would rewrite the
  route and its test to carry a field that belongs to a different lifetime.
- **The release job gains a checkout.** It has no source tree today, only the
  downloaded artifacts, so `--notes-file` is impossible until it does. Anything
  placed in `out/` becomes a release asset: `changelog.json` belongs there and the
  notes markdown does not.
- **A build from a source tarball reports no update.** With no `.git`, describe
  falls back to the manifest version and the comparator compares it honestly. A
  dirty or ahead build is silent by §5.
- **The first minor release is a default change, not a migration.** Channel `rc`
  becomes channel `stable` for new installs, and the tag format is already
  numerically ordered by then.
- **`ralphy update` gains a `--handoff <pid>` mode (§11).** The terminal path
  keeps its tree kill, because a terminal outside the ADE is not in the
  daemon's tree. The daemon gains one route that spawns a child and one reason
  to shut down by itself. The rollback belongs to the hand-over only: in a
terminal the operator sees a failed start and can act on it.

## Compliance

- §1 (the closed set of kinds): checked by the `changelog` job in
  `.github/workflows/ci.yml` (`cargo run -q -p xtask -- changelog --check`),
  which fails on an unknown `kind:`.
- §2: not checked by code: that only the fold writes `CHANGELOG.md` is
  reviewed in the PR.
- §3: checked by the `changelog` job in `.github/workflows/ci.yml` (step "A
  user-visible change carries a fragment").
- §4 (a leaf crate): checked by `crates/xtask/tests/crate_dependencies.rs`
  (`core_and_adapters_keep_their_dependency_edges`), which fails when
  `ralphy-release` or `ralphy-pricing` depends on any workspace crate.
- §4 (the daemon's only outbound seam besides peers): not checked by code:
  reviewed in the PR.
- §5 (both tag spellings order by their number; a build that is ahead is
  never told to update): not checked by code: behaviour tests pin it
  (`the_dotted_spelling_outranks_the_undotted_one_it_replaces`,
  `a_development_build_is_never_offered_an_update` in `crates/ralphy-release`).
  Reviewed in the PR.
- §5 (`--match 'v*'` in both `build.rs`): not checked by code: reviewed in the PR.
- §6 (a failed fetch leaves the cache alone): not checked by code: a
  behaviour test pins it (`a_failed_fetch_leaves_the_prior_cache_alone` in
  `crates/ralphy-release/src/fetch.rs`). Reviewed in the PR.
- §7: not checked by code: reviewed in the PR.
- §8 (the archive is verified against its checksum): not checked by code:
  behaviour tests pin it (`a_flipped_byte_is_refused`,
  `an_archive_is_only_taken_with_its_checksum` in `crates/ralphy-cli/src/update`).
  Reviewed in the PR.
- §8 (no unattended update): not checked by code: reviewed in the PR.
- §9 (the request carries nothing that identifies an installation): not
  checked by code: a behaviour test pins it
  (`a_missing_cache_is_fetched_and_written` in
  `crates/ralphy-release/src/fetch.rs`). Reviewed in the PR.
- §10 (the length caps): checked by the `changelog` job in
  `.github/workflows/ci.yml` (`cargo run -q -p xtask -- changelog --check`).
- §11 (a machine client is refused; the button is offered only to a build
  that is behind and not under systemd): not checked by code: behaviour tests
  pin it (`the_update_is_refused_to_a_machine_client`,
  `only_a_build_that_is_behind_and_not_under_systemd_is_offered_the_update`
  in `crates/ralphy-daemon`). Reviewed in the PR.
- §11 (the hand-over, the rollback, and no TOTP code since 2026-12-29): not
  checked by code: reviewed in the PR.
- §12 (the scripts): checked by `.github/scripts/check-install-sh.sh`, run
  by the `linux-install` and `macos-install` jobs of
  `.github/workflows/release.yml`, and by its `windows-install` job for
  `install.ps1`, against a fixture release built from the
  commit: a first run, a repair run, a wrong checksum, root with no terminal
  and allowed root on Linux, the launchd agent on macOS, the elevated runner
  with `-Daemon` on Windows, and `shellcheck` on Linux.
- §12 (the binary): not checked by code: behaviour tests pin it
  (`only_the_first_registration_starts_a_daemon`,
  `an_elevated_windows_shell_registers_but_does_not_start`,
  `only_the_marked_block_is_removed`,
  `purge_deletes_the_store_and_nothing_beside_it`,
  `purge_refuses_a_project_folder_and_the_home_folder`,
  `the_json_shape_is_pinned`, and `a_host_with_doctor_shows_the_doctor_result`
  with `a_host_older_than_doctor_shows_the_probe_result` in
  `crates/ralphy-cli`). That `ralphy host add` keeps working with no
  terminal and as root is a live check, reviewed in the PR.
- §13: checked by tests in `crates/ralphy-cli/src/update/` (the order of the
  steps, the way back and the one meaning of healthy) and in `crates/ralphy-daemon`
  (`one_process_at_a_time_updates_a_store`,
  `a_daemon_whose_update_went_back_seals_nothing`).
