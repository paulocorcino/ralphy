//! When the daemon replaces the **peer key** (ADR-0110 D6): once after its start,
//! when the store has the record of a replacement, and once each time the tunnel of
//! a host that waits comes up, with a pause for the same host. There is no timer. The
//! work is a `ralphy host` flow, as the other ones; the record keeps its steps.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use super::key::replacement::Replacement;
use super::PeerDescriptor;
use crate::dispatch::{self, Child};

/// How long one run can take. The command has a shorter limit of its own, which also
/// ends it when this daemon is gone. A run that is stopped continues at the next one.
const LIMIT: Duration = Duration::from_secs(600);

/// After a run that the tunnel of a host asked for, how long this host asks for no other
/// one: a tunnel that drops often would start one each time.
const PAUSE: Duration = Duration::from_secs(600);

/// The replacement of the store that this process serves.
static SERVED: OnceLock<KeyReplacement> = OnceLock::new();

/// Why a run is asked for.
enum Asked {
    AtStart,
    TunnelIsUp(Box<PeerDescriptor>),
}

impl Asked {
    /// The id of the host whose tunnel asked.
    fn by(&self) -> Option<&str> {
        match self {
            Asked::AtStart => None,
            Asked::TunnelIsUp(host) => Some(&host.daemon_id),
        }
    }
}

/// The runs over one store: one at a time.
struct KeyReplacement {
    store: PathBuf,
    /// What no run has looked at yet.
    asked: Mutex<Vec<Asked>>,
    /// Held while a run works: the end of the last run that each host asked for.
    turn: Mutex<HashMap<String, Instant>>,
    pause: Duration,
}

/// Runs what is left of a replacement in `store`, on a thread of its own, and lets
/// the tunnels ask for the next runs.
pub(crate) fn start(store: PathBuf) {
    let served = SERVED.get_or_init(|| KeyReplacement::of(store));
    served.ask_on_a_thread(Asked::AtStart);
}

/// The tunnel of `host` came up. It does nothing in a process that serves no store.
pub(crate) fn tunnel_is_up(host: &PeerDescriptor) {
    if let Some(served) = SERVED.get() {
        served.ask_on_a_thread(Asked::TunnelIsUp(Box::new(host.clone())));
    }
}

impl KeyReplacement {
    fn of(store: PathBuf) -> KeyReplacement {
        KeyReplacement {
            store,
            asked: Mutex::default(),
            turn: Mutex::default(),
            pause: PAUSE,
        }
    }

    // Not a task of the runtime: the stop of the daemon would wait for its end.
    fn ask_on_a_thread(&'static self, asked: Asked) {
        let thread = std::thread::Builder::new().name("peer-key-replacement".into());
        if let Err(e) = thread.spawn(move || self.ask(asked, &replace_key)) {
            tracing::warn!(error = %e, "could not start the replacement of the peer key");
        }
    }

    /// Calls `run` when `asked` finds work. While another run works it only leaves
    /// `asked` there, and that thread looks at it after its run.
    fn ask(&self, asked: Asked, run: &dyn Fn(&Path) -> Result<()>) {
        self.list().push(asked);
        while !self.list().is_empty() {
            let mut ended = match self.turn.try_lock() {
                Ok(turn) => turn,
                Err(TryLockError::Poisoned(e)) => e.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            let asked = std::mem::take(&mut *self.list());
            ended.retain(|_, end| end.elapsed() < self.pause);
            let done = self.with_work(&asked, &ended).and_then(|with_work| {
                if with_work.is_empty() {
                    return Ok(());
                }
                let done = run(&self.store);
                let hosts = with_work.into_iter().filter_map(Asked::by);
                ended.extend(hosts.map(|id| (id.to_owned(), Instant::now())));
                done
            });
            if let Err(e) = done {
                let error = format!("{e:#}");
                tracing::warn!(error, "the SSH key of Ralphy is not replaced on every host");
            }
        }
    }

    /// Each of `asked` that needs a run; `ended` has the hosts that are in their pause.
    /// With no record there is never work.
    fn with_work<'a>(
        &self,
        asked: &'a [Asked],
        ended: &HashMap<String, Instant>,
    ) -> Result<Vec<&'a Asked>> {
        let Some(record) = Replacement::read(&self.store)? else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for asked in asked {
            let has_work = match asked {
                Asked::AtStart => true,
                Asked::TunnelIsUp(host) if ended.contains_key(&host.daemon_id) => false,
                Asked::TunnelIsUp(host) => record.waits_for(&self.store, host)?,
            };
            if has_work {
                found.push(asked);
            }
        }
        Ok(found)
    }

    fn list(&self) -> MutexGuard<'_, Vec<Asked>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Runs the flow of the CLI, and logs what it says.
fn replace_key(store: &Path) -> Result<()> {
    let program = dispatch::ralphy_exe();
    let argv = dispatch::REPLACE_KEY_ARGV;
    let child = dispatch::dispatch(&dispatch::ProcessSpawner, &program, &argv, store, None)
        .context("starting the replacement of the peer key")?;
    let (code, said) = end_within(child, LIMIT)?;
    for line in said.lines() {
        tracing::info!("replacing the peer key: {line}");
    }
    if code != Some(0) {
        bail!("the command ended with the exit code {code:?}");
    }
    Ok(())
}

/// The exit code of `child` and what it said. It is ended after `limit`.
pub(super) fn end_within(
    mut child: Box<dyn Child>,
    limit: Duration,
) -> Result<(Option<i32>, String)> {
    let pid = child.pid();
    let (ended, end) = mpsc::channel();
    std::thread::Builder::new()
        .name("peer-key-replacement-output".into())
        .spawn(move || {
            if ended.send(read_to_the_end(child.as_mut())).is_err() {
                tracing::debug!("the replacement of the peer key ended after its limit");
            }
        })
        .context("reading the replacement of the peer key")?;
    if let Ok(done) = end.recv_timeout(limit) {
        return done;
    }
    if let Some(pid) = pid {
        ralphy_proc_util::kill_tree_by_pid(pid);
    }
    bail!("the command did not end in {limit:?}")
}

fn read_to_the_end(child: &mut dyn Child) -> Result<(Option<i32>, String)> {
    let mut said = Vec::new();
    if let Some(mut output) = child.take_output() {
        output
            .read_to_end(&mut said)
            .context("reading what the command says")?;
    }
    let code = child.wait().context("waiting for the command")?;
    Ok((code, String::from_utf8_lossy(&said).into_owned()))
}

#[cfg(test)]
mod tests;
