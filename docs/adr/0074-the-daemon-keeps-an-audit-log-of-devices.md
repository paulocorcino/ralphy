# The daemon keeps an audit log of each device and what it did

Status: accepted
Kind: structural
Protects: security, observability and cost

Amended by ADR-0109 (proposed): D1, the device key is a sealed secret of the store; it is not replaced, so each device keeps its ID.

## Context

The daemon cannot say which device made a change. The session cookie
(`crates/ralphy-daemon/src/cookie.rs`) carries the session epoch, its times
and its kind, and nothing about the browser. No code reads the client's
address. Login, logout and the requests that change state leave no record.
When three devices share one **desk layout**, a wrong change cannot be traced
to the device that sent it.

The operator wants a record of who connected, from where, with what, and what
each device did. Data that the browser reports about itself is wanted too,
even when it can be false, because it helps an investigation.

Measured facts:

- Behind dev tunnels, the client's public address arrives in `X-Real-IP`,
  with `X-Forwarded-Host` (measured 2026-09-21, recorded in
  `routes/guard.rs`). The TCP peer is the tunnel agent on loopback, so the
  socket address alone is useless there.
- With `Accept-CH` and `Critical-CH` on the response, Chromium 148 on
  Windows sends the high-entropy client hints (`Sec-CH-UA-Platform-Version`,
  `-Model`, `-Arch`, `-Bitness`, `-Full-Version-List`) on the next request,
  also over plain http on loopback (measured 2026-10-04 with Playwright and a
  probe server).
- Seven real devices through dev tunnels (2026-10-04, probe server; Edge 153
  on Windows 11, Safari 17.6 on macOS, Safari 26.6 on iPhone and iPad,
  Chrome 148 on Android 12):
  - `X-Real-IP` and `X-Forwarded-For` carried the public address on every
    device. The iPhone on a mobile network showed a different address.
  - Safari sends no client hints. On Safari the user agent string and the
    facts the page reads are the only sources. Firefox was not measured.
  - Safari on iPhone reports `iPhone OS 18_7` with `Version/26.6.1`: the
    system version in the user agent is frozen, and the `Version/` token
    follows the real one.
  - Safari on iPad reports `Macintosh` and `MacIntel`, with
    `maxTouchPoints` 5. A Mac reports 0.
  - Chrome on Android reports `Android 10; K` in the user agent; the client
    hints report `12.0.0` and the model `moto g(30)`.
  - Edge on a Windows desktop answered `pointer: none` and `hover: none`, so
    the pointer media queries do not decide the form of a device alone.
  - `document.fonts.check` returned true for every font on every device, so
    it is not a fact.
- Playwright's three engines on one Windows 11 machine (2026-10-04,
  `tests/browser/security/wb_device_audit.py`): Firefox 150 sends no client
  hints and reports the graphics card as `NVIDIA GeForce GTX 980` on a
  machine with an RTX 3060, so Firefox's graphics card is a generic model.
  Playwright's WebKit reports a Mac user agent on Windows.

## Decision

**D1. A device has an ID that the daemon issues.** The daemon sets the
cookie `ralphy_device` only on `GET /api/session` when the request does not
carry a valid one. Each page load reads it first. On a first visit the page
sends several requests together, and if each of them set a cookie, the
browser would keep the last ID and the others would show as devices of their
own (measured on an iPad, 2026-10-05). A request with no valid cookie that
is not this read is recorded with no device. This is a limit: the requests a
first visit sends before the read answers have no device, and so has a page
that was open before the daemon started to issue IDs and only uses its
WebSocket connections, until it is loaded again. The page opens its socket
only after the read answers, or after the 8 s handshake deadline, because
the daemon reads the device once, at the upgrade: the console lines of a
first visit name the device (#834). The value is 16 random bytes and an HMAC of them, keyed by
`daemon-device-key`, a key of its own in the daemon's store (owner-only).
The cookie has no session epoch, so the ID stays the same across logout and
login, and a new access token does not change it. It lives 400 days. It is `HttpOnly` and
`SameSite=Strict`, and `Secure` under the same rule as the session cookie.
The session cookie does not change.

**D2. Every recorded fact has a source: `server` or `client`.** `server` is
what the daemon read from the request headers. `client` is what the page
reported about itself. **No access decision reads a device fact or a device
ID.** They are records, not credentials.

**D3. The audit log is one file, `daemon-audit.jsonl`, in the daemon's
store.** It is owner-only, like `daemon-token`. The daemon only appends, one
line per event, each line in one write. Lines older than 90 days are removed,
and the file is kept under 20 MiB. The daemon prunes on its first write
after it starts, and then at most once a day.

**D4. The events are `login_ok`, `login_failed`, `logout`, `device_facts`,
`device_profile_changed`, `action` and `command` (D12).** An `action` is each authorized
`/api/*` request with method POST, PUT, PATCH or DELETE: its method, its path
without the query string, its status, the device and the actor. **A line
never holds a request body, a query string, a cookie or an `Authorization`
value.**

**D5. The page sends its facts to `POST /api/device/facts`, once for each
page load.** A report with no device gets `409` and writes nothing: the page
sends it again a second later, at most five times. The body is a fixed shape, capped at 16 KiB. Each string is cut
at a fixed length, and fields outside the shape are dropped.

**D6. The daemon normalizes; the browser only collects.** The rules that turn
raw facts into `os`, `browser`, `engine`, `form` and a model hint are Rust
code with closed enums. Each line records the rules' version
(`normalizer`) and keeps the raw facts, so an old line can be normalized
again. When two sources disagree, the line lists the field in `conflicts`.
The normalizer does not pick one silently.

**D7. No outside call finds a device fact.** The public address comes from
the front's `X-Real-IP`. A request with no front (the operator's own
computer, or a computer on the local network) is recorded with the address
at the other end of its TCP connection. No address lookup service, no STUN server, no
GeoIP database. The `connect-src 'self'` policy does not change.

**D8. A request with an `Authorization` header records the actor
`bearer`.** A peer daemon and a machine client both send one, and the
request does not say which peer sent it. The device behind the other daemon
does not cross the peer link.

**D9. The ADE reads the log only through `GET /api/audit/devices` and
`GET /api/audit/events`.** The daemon owns the fact. The page keeps no copy.

**D10. The device ID is the key that joins the daemon's other records to a
device.** A record outside the audit log that names a device (for example
the traffic summary of a console socket) writes the device ID only, in the
same form as the audit log. It never writes the cookie value with its HMAC:
the HMAC is what makes the ID hard to forge, and such a record is read by
more people and tools than the daemon's guard. The record reads the ID from
the request that opened it, an HTTP request or a WebSocket upgrade. D2
applies to it: no access decision reads it.

**D11. A `device_facts` report names the tab.** The D5 body carries the
tab's holder ID: the ID that the console sockets already send, kept in
`sessionStorage`, so it is the same across a reload of the tab and differs
between tabs. Its source is `client`. A record that knows only the holder
joins to a device through the `device_facts` line of that tab.

**D12. A command-socket verb that changes state is a `command` line.** The
command route (`POST /api/command`), the spawn channel of the page
socket `/ws` and the peer form (`POST /api/peer/command`)
carry most of the changes to a project: branch, commit, push, discard, file
writes, a run. A verb records a line when its effect class (ADR-0036 §2) is
Mutate, Write or Spawn, so a new verb is recorded without a list to keep. A
read verb records nothing. The line holds the verb, the project the verb
names as the caller sent it, the device, the actor and the address. **It
never holds the verb's arguments** (a commit message, a path, a file's
content), by the same rule as D4. The line is written when the verb is
asked for, before any routing, so a verb that is refused or relayed to a peer
is still recorded. The line does not hold the result: the result of a run is
in the run's own records. A verb relayed to a peer writes one line here with
the browser's device, and one line on the peer with the actor `bearer`
(D8).

## Consequences

- Deleting `daemon-device-key` gives every device a new ID. Old lines keep
  the old ID.
- The log tells a reader which networks and devices the operator uses. It is
  a secret in the sense of ADR-0072 D7, and it gets the same file protection
  as the token.
- Logout still ends every session. This ADR adds no way to end the session
  of one device.

## Considered options

- **The FingerprintJS library.** It computes an identifier in the browser,
  which a client can forge. Its own documentation says the open-source
  version has low accuracy. The accurate version is a hosted service, which
  breaks D7.
- **The device ID inside the session cookie.** The ID would change at each
  login. Adding a field changes the cookie format, which signs out every
  browser once.
- **A device key pair in the browser (WebCrypto), signed at login.** This is
  stronger proof that a request comes from the same browser. It is useful
  only together with per-device revocation, which needs a session store on
  the server (ADR-0032 §4 has none). Not now.

## Compliance

- D1: checked by `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`a_browser_gets_one_device_cookie_and_a_forged_one_is_replaced`,
  `only_the_session_read_gives_a_device_cookie`).
- D2: not checked by code: manual: reviewed in the PR (no guard or policy
  code reads the device module).
- D3: checked by `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`an_action_line_keeps_the_path_and_drops_the_query_and_the_body`, which
  checks the file is owner-only) and `crates/ralphy-daemon/src/audit/tests.rs`
  (the two `prune_*` tests).
- D4: checked by `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`an_action_line_keeps_the_path_and_drops_the_query_and_the_body`,
  `a_login_and_a_replayed_login_are_recorded_with_the_server_facts`).
- D5: checked by `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`a_facts_body_over_the_cap_is_refused`,
  `device_facts_with_no_device_are_refused`) and
  `crates/ralphy-daemon/ui-tests/wb-device.test.mjs` (the 409 report test).
- D6: not checked by code: manual: reviewed in the PR. The rules are pinned
  on the measured devices by `crates/ralphy-daemon/src/audit/normalize/tests.rs`.
- D7: checked by `crates/ralphy-daemon/src/tests/`
  (`every_response_carries_the_security_headers`, which pins
  `connect-src 'self'`).
- D8: not checked by code: manual: reviewed in the PR.
- D9: checked by `crates/ralphy-daemon/tests/shared_replies.rs`
  (`the_audit_log_reads_are_the_shared_replies`) and
  `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`the_device_list_marks_the_device_that_asks`). That the page keeps no
  copy is not checked by code: manual: reviewed in the PR.
- D10: checked by `crates/ralphy-daemon/src/routes/ws_session/traffic.rs`
  (`the_keys_name_the_session_or_the_peer_and_the_tab`, which checks the
  summary keeps the device and writes it as 32 hex digits).
- D11: checked by `crates/ralphy-daemon/src/tests/audit_routes.rs`
  (`device_facts_are_recorded_once_and_again_when_the_profile_changes`).
- D12: checked by `crates/ralphy-daemon/src/routes/audit_layer.rs`
  (`a_command_that_changes_state_is_a_line_and_a_read_is_not`),
  `crates/ralphy-daemon/tests/command_audit.rs`
  (`a_command_that_changes_state_is_recorded_with_its_device`) and
  `crates/ralphy-daemon/tests/shared_replies.rs`
  (`the_audit_log_reads_are_the_shared_replies`, through
  `POST /api/peer/command`).
- Amendment 2026-10-05: checked by
  `crates/ralphy-daemon/tests/console_audit.rs`
  (`a_launch_and_a_takeover_are_recorded_and_a_reattach_is_not`) and
  `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs`
  (`a_relayed_request_records_a_launch_or_a_takeover_and_nothing_else`).

## Amendment 2026-10-05 — console launches and take-overs

This changes D4. A console channel of the page socket `/ws` starts a shell or an
agent, the same effect as a `run` verb (D12), and D4 did
not record it. Two events are added:

- **`console_launch`**: an upgrade that spawned a new session on this
  daemon, or that the daemon relayed to a peer as a launch. The line names
  the session ID (when this daemon owns it), the agent (`console` or the
  vendor, never a startup command, which can hold a secret), the project,
  the peer's daemon ID (when a peer hosts the session) and the holder. A
  launch that joins a live session spawns nothing and writes no line.
- **`console_takeover`**: a reattach with `takeover=1` that was accepted.
  The writer slot of a running agent changes hands, so it is recorded with
  the session ID and the holder.

A relayed request writes one line on the daemon the browser reached, with
the device, and the peer writes its own line with the actor `bearer` (D8).

A reattach, a watch, the reattach after a console sleeps, and a refused
upgrade are **not** recorded. They happen often, they mean nothing for
security, and D3 caps the file for security events. They are in the daemon
log: the traffic summary of each console socket and one line for each
refused upgrade.

## Amendment 2026-10-12 — the traffic summary records the network the page reported

Issue #690. A console socket's URL may carry the network that the browser
reports in `navigator.connection`: `net` (the effective type), `net_rtt` (ms)
and `net_down` (Mbit/s). The traffic summary of the socket (D10) writes them
as `net_type`, `net_rtt_ms` and `net_downlink_mbps`. The peer relay forwards
them, so the peer's own summary has them too.

These are client facts, as in D5: a page can report anything. D2 applies to
them: no decision reads them, and only the log writes them. A value outside
the closed set (`slow-2g`, `2g`, `3g`, `4g`), or a number that does not parse,
is absent. The daemon never guesses a value. Safari has no
`navigator.connection`, so its lines have none of these fields.

## Amendment 2026-10-12 — a login used from a second device is reported to the operator

Status: accepted. Depends on the login ID of the ADR-0032 amendment of the
same date.

**Context.** A pentest on 2026-10-12 replayed a session cookie from a
container. The log showed it clearly (Linux, software GPU, UTC, unlike every
device of the operator), but only when someone read the log. Nothing told the
operator while it happened.

**Decision.**

- Each audit line written under a login names its login ID, next to the
  device. `login_ok` records the device that signed in.
- When a login opens a console (`console_launch`) or runs a state-changing
  verb (D12) from a device ID that is not the one on its `login_ok`, the
  daemon writes one **`login_other_device`** line, once per pair of login and
  device.
- Every open ADE page of the operator shows a notice: the device facts
  of the new device, what it did, and a button that revokes that login. The
  channel that carries the notice to the page is chosen in the issue, from
  the fact index in docs/ARCHITECTURE.md §7; this amendment adds no new path
  between daemon and browser by itself.

**The channel and the dismissal, as built.** The daemon sends the verb
`logins.dirty` on the existing push bus (channel 0 of the page socket). The
page then reads the notices of `GET /api/audit/logins/notices`, which the
daemon reads from the audit log. "This was me" posts to
`POST /api/audit/logins/dismiss` with the login and the device; the daemon
writes one `login_notice_dismissed` line, and the notice of that pair is no
longer shown. No polling timer was added. The device the notice names
cannot dismiss it: the daemon answers `403` and writes nothing, so an intruder
who replays the cookie cannot hide the notice about itself. A real second
device of the operator is dismissed from another device.

**D2 still holds.** The notice is a record shown to a human. No access
decision reads the device ID, except the dismiss rule above, which guards only
the notice; the request that triggered the line succeeds as before. The human decides, and the revoke is the action.

**Limits, stated so they are not mistaken for a guarantee.**

- The device cookie is not a credential (D2). An intruder who copies it
  together with the session cookie looks like the operator's device, and no
  notice fires. The notice catches a replay from another browser, not a full
  copy of the browser profile.
- The operator's own browser fires the notice too after its device cookie is
  cleared. The notice names the device facts, so the operator can tell.
