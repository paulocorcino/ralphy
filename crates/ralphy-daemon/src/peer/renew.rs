//! When the daemon reads the new access token of a **peer** on another machine (ADR-0109
//! D6): after the peer refused the one it has. The reading is a `ralphy host` flow, which
//! saves the token itself. A host that keeps refusing is asked later each time, and not
//! at all once asking again cannot help.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use super::key_replacement::end_within;
use super::tunnel::{wait_after, LONGEST_WAIT};
use super::{known_in, read_peer_store, PeerDescriptor};
use crate::dispatch;

/// The `kind` of the `failed` line of the flow when the host answered and gives no token
/// that can help.
pub const HOST_KEEPS_TOKEN: &str = "host_keeps_token";

/// The `kind` of the `failed` line when the host gives the token that is saved here.
pub const TOKEN_UNCHANGED: &str = "token_unchanged";

/// The `kind` of a `failed` line of a sign-in that a retry soon only repeats: a refused
/// key, and a host key that changed or is not known (ADR-0109 amendment of D6).
const SIGN_IN_KINDS: [&str; 3] = ["auth_refused", "host_key_changed", "host_key_unknown"];

/// How long one reading can take: two sign-ins of 15 s, and the commands on the host.
const LIMIT: Duration = Duration::from_secs(120);

/// The readings for the store that this process serves.
static SERVED: OnceLock<Renewals> = OnceLock::new();

/// Lets the refused tokens of the peers of `store` be read again.
pub(crate) fn start(store: PathBuf) {
    SERVED.get_or_init(|| Renewals::of(store));
}

/// `host` refused its token. It does nothing in a process that serves no store. It tells
/// if the readings go on, running or waiting for the next try.
pub(crate) fn token_refused(host: &PeerDescriptor) -> bool {
    let Some(served) = SERVED.get() else {
        return false;
    };
    if served.takes_turn(&host.daemon_id, Instant::now()) {
        served.ask_on_a_thread(host.clone());
    }
    served.reads_on(&host.daemon_id)
}

/// `host` accepted its token.
pub(crate) fn token_accepted(host: &PeerDescriptor) {
    if let Some(served) = SERVED.get() {
        served.accepted(&host.daemon_id, Instant::now());
    }
}

/// `peer` as the store has it now, for a task that lives longer than its token.
pub(crate) async fn as_stored(peer: PeerDescriptor) -> PeerDescriptor {
    let Some(served) = SERVED.get() else {
        return peer;
    };
    let (known, _) = read_peer_store(served.store.join("peers")).await;
    let now = known.into_iter().find(|k| k.daemon_id == peer.daemon_id);
    now.unwrap_or(peer)
}

/// Ends the readings of `id` in a process that serves `store`.
#[cfg(test)]
pub(crate) fn ended_for_test(store: PathBuf, id: &str) {
    start(store);
    let served = SERVED.get().expect("started above");
    served.takes_turn(id, Instant::now());
    served.end_turn(id, Turn::Over, Instant::now());
}

/// Whether the readings of `id` go on.
#[cfg(test)]
pub(crate) fn reads_on_for_test(id: &str) -> bool {
    SERVED.get().is_some_and(|served| served.reads_on(id))
}

/// What a reading ended with. An error is one that a later reading may not have.
#[derive(Debug, PartialEq, Eq)]
enum Read {
    /// The store has the new token.
    Saved,
    /// The host answered, and asking it again cannot help.
    HostKeepsToken(String),
    /// The host gave no new token, or a sign-in did not pass. The next try waits the
    /// longest.
    LongWait(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Free,
    Taken,
    /// Nothing more is asked, until the host accepts its token or the daemon starts again.
    Over,
}

/// The readings for one host since it last accepted its token.
struct Asked {
    turn: Turn,
    times: usize,
    next_at: Instant,
    last_at: Instant,
    /// The token in the store comes from a reading.
    saved: bool,
}

impl Asked {
    fn end_turn(&mut self, turn: Turn, now: Instant, wait: Duration) {
        self.turn = turn;
        self.last_at = now;
        self.next_at = now + wait;
        self.times += 1;
    }
}

struct Renewals {
    store: PathBuf,
    hosts: Mutex<HashMap<String, Asked>>,
}

impl Renewals {
    fn of(store: PathBuf) -> Renewals {
        Renewals {
            store,
            hosts: Mutex::default(),
        }
    }

    /// Whether the host `id` can be asked at `now`. The caller then has its one turn.
    fn takes_turn(&self, id: &str, now: Instant) -> bool {
        let mut hosts = self.lock();
        let asked = hosts.entry(id.to_owned()).or_insert(Asked {
            turn: Turn::Free,
            times: 0,
            next_at: now,
            last_at: now,
            saved: false,
        });
        let can_ask = asked.turn == Turn::Free && now >= asked.next_at;
        if can_ask {
            asked.turn = Turn::Taken;
        }
        can_ask
    }

    // Not a task of the runtime: the stop of the daemon would wait for its end.
    fn ask_on_a_thread(&'static self, host: PeerDescriptor) {
        let id = host.daemon_id.clone();
        let thread = std::thread::Builder::new().name("peer-token".into());
        let started = thread.spawn(move || self.ask(&host, &read_token, &Instant::now));
        if let Err(e) = started {
            self.end_turn(&id, Turn::Free, Instant::now());
            tracing::warn!(error = %e, "could not start reading the new token of a peer");
        }
    }

    /// Runs `read` for `host`, whose turn the caller has, and ends that turn.
    fn ask(
        &self,
        host: &PeerDescriptor,
        read: &dyn Fn(&Path, &str) -> Result<Read>,
        clock: &dyn Fn() -> Instant,
    ) {
        let (id, peer) = (host.daemon_id.as_str(), host.environment.as_str());
        if !self.is_in_store(host) {
            // A dial with the token before: the store has another one already.
            self.with(id, |asked| asked.turn = Turn::Free);
            return;
        }
        if self.with(id, |asked| asked.saved) == Some(true) {
            tracing::warn!(
                peer,
                "the peer refuses its new token too: add the host again"
            );
            self.end_turn(id, Turn::Over, clock());
            return;
        }
        let turn = match read(&self.store, id) {
            Ok(Read::Saved) => {
                tracing::info!(peer, "read the new token of a peer");
                self.with(id, |asked| asked.saved = true);
                Turn::Free
            }
            Ok(Read::HostKeepsToken(why)) => {
                tracing::warn!(peer, why, "the host gives no new token: add the host again");
                Turn::Over
            }
            Ok(Read::LongWait(why)) => {
                tracing::warn!(peer, why, "the host gives no new token yet");
                self.end_turn_with(id, Turn::Free, clock(), LONGEST_WAIT);
                return;
            }
            Err(e) => {
                let error = format!("{e:#}");
                tracing::warn!(peer, error, "could not read the new token of a peer");
                Turn::Free
            }
        };
        self.end_turn(id, turn, clock());
    }

    fn is_in_store(&self, host: &PeerDescriptor) -> bool {
        let known = known_in(&self.store.join("peers"));
        let found = known.iter().find(|k| k.daemon_id == host.daemon_id);
        found.is_some_and(|k| k.token == host.token)
    }

    fn end_turn(&self, id: &str, turn: Turn, now: Instant) {
        self.with(id, |asked| {
            let wait = wait_after(asked.times);
            asked.end_turn(turn, now, wait);
        });
    }

    fn end_turn_with(&self, id: &str, turn: Turn, now: Instant, wait: Duration) {
        self.with(id, |asked| asked.end_turn(turn, now, wait));
    }

    /// Whether the host `id` is, or will be, read again.
    fn reads_on(&self, id: &str) -> bool {
        let reads = |asked: &mut Asked| asked.turn != Turn::Over && !asked.saved;
        self.with(id, reads).unwrap_or(true)
    }

    /// The wait stays for a while: a host that accepts and refuses in turns is not asked
    /// in a loop either.
    fn accepted(&self, id: &str, now: Instant) {
        let mut hosts = self.lock();
        let Some(asked) = hosts.get_mut(id) else {
            return;
        };
        asked.saved = false;
        if asked.turn == Turn::Over {
            asked.turn = Turn::Free;
        }
        if asked.turn == Turn::Free && now >= asked.last_at + LONGEST_WAIT {
            hosts.remove(id);
        }
    }

    fn with<T>(&self, id: &str, change: impl FnOnce(&mut Asked) -> T) -> Option<T> {
        self.lock().get_mut(id).map(change)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Asked>> {
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Runs the flow of the CLI for the host `id`.
fn read_token(store: &Path, id: &str) -> Result<Read> {
    let program = dispatch::ralphy_exe();
    let argv = dispatch::refresh_token_argv(id);
    let child = dispatch::dispatch(&dispatch::ProcessSpawner, &program, &argv, store, None)
        .context("starting to read the new token")?;
    let (code, said) = end_within(child, LIMIT)?;
    what_it_did(code, &said)
}

/// What the flow that ended with `code` did, from the lines it printed.
fn what_it_did(code: Option<i32>, said: &str) -> Result<Read> {
    if code == Some(0) {
        return Ok(Read::Saved);
    }
    let failed = said
        .lines()
        .filter_map(|line| serde_json::from_str::<Failed>(line).ok())
        .find(|line| line.event == "failed");
    match failed {
        Some(failed) if failed.kind == HOST_KEEPS_TOKEN => Ok(Read::HostKeepsToken(failed.message)),
        Some(failed) if failed.kind == TOKEN_UNCHANGED => Ok(Read::LongWait(failed.message)),
        Some(failed) if SIGN_IN_KINDS.contains(&failed.kind.as_str()) => {
            Ok(Read::LongWait(failed.message))
        }
        Some(failed) => bail!("{}", failed.message),
        None => bail!("the command ended with the exit code {code:?}"),
    }
}

/// The last line that a failed flow prints as JSON.
#[derive(serde::Deserialize)]
struct Failed {
    event: String,
    kind: String,
    message: String,
}

#[cfg(test)]
mod tests;
