//! The process-wide shell environment that every spawn reads: the last good
//! result, its state, and one warning per failure reason.
// ADR-0032 amendment of 2026-12-06, decisions 3 to 5.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
#[cfg(unix)]
use std::sync::Condvar;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use super::Resolved;

/// The names and values a child gets from the shell environment.
pub type ShellVars = Vec<(OsString, OsString)>;

/// Where the shell environment stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEnvState {
    /// The daemon has not started the shell environment (a test, a library caller).
    NotUsed,
    /// The first resolve has not finished.
    Pending,
    /// The last resolve succeeded.
    Resolved,
    /// The last resolve failed; children get the last good result, else the
    /// daemon's own environment.
    Failed,
}

/// The state, the reason of a failure, and the names the shell environment adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellEnvStatus {
    pub state: ShellEnvState,
    pub reason: Option<String>,
    pub names: Vec<String>,
}

#[derive(Default)]
struct State {
    started: bool,
    #[cfg(unix)]
    running: bool,
    good: Option<Arc<ShellVars>>,
    failure: Option<String>,
    warned: HashSet<&'static str>,
    #[cfg(unix)]
    stamps: Option<unix::Stamps>,
}

struct Cache {
    state: Mutex<State>,
    #[cfg(unix)]
    done: Condvar,
}

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Cache {
        state: Mutex::new(State::default()),
        #[cfg(unix)]
        done: Condvar::new(),
    })
}

/// A panic while the lock was held leaves plain data that is still valid.
fn lock() -> MutexGuard<'static, State> {
    cache().state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Start the shell environment and resolve it once. Blocking: `serve` runs it
/// in `spawn_blocking` and does not wait for it.
pub fn start_background() {
    if std::env::var_os(super::RESOLVING_ENV).is_some() {
        // This process runs inside a resolve: a second one would never end.
        return;
    }
    lock().started = true;
    platform::refresh();
}

/// The shell environment for the next child; empty until [`start_background`].
pub fn current() -> Arc<ShellVars> {
    if !lock().started {
        return Arc::default();
    }
    platform::refresh();
    lock().good.clone().unwrap_or_default()
}

/// The state of the shell environment, with names and never values.
pub fn status() -> ShellEnvStatus {
    let s = lock();
    let state = match (s.started, &s.failure, &s.good) {
        (false, _, _) => ShellEnvState::NotUsed,
        (true, Some(_), _) => ShellEnvState::Failed,
        (true, None, Some(_)) => ShellEnvState::Resolved,
        (true, None, None) => ShellEnvState::Pending,
    };
    let names = s.good.as_deref().map_or_else(Vec::new, |vars| {
        added_names(vars, |name| std::env::var_os(name))
    });
    ShellEnvStatus {
        state,
        reason: s.failure.clone(),
        names,
    }
}

/// The names a child gets whose value differs from `own`, the daemon's own environment.
fn added_names(vars: &ShellVars, own: impl Fn(&OsStr) -> Option<OsString>) -> Vec<String> {
    vars.iter()
        .filter(|(k, v)| !crate::child_env::is_shell_only(k) && own(k).as_ref() != Some(v))
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect()
}

/// Keep `outcome`: a success replaces the last good result; a failure keeps
/// it and logs one warning per `reason`. The log holds no value of the profile.
fn record(outcome: Result<Resolved, (&'static str, String)>) {
    let mut s = lock();
    match outcome {
        Ok(resolved) => {
            let vars = resolved
                .vars
                .into_iter()
                .map(|(k, v)| (OsString::from(k), OsString::from(v)))
                .collect();
            s.good = Some(Arc::new(vars));
            s.failure = None;
        }
        Err((reason, message)) => {
            if s.warned.insert(reason) {
                tracing::warn!(
                    reason,
                    error = %message,
                    "the shell environment could not be read; children get the last good \
                     one, else the daemon's own environment"
                );
            }
            s.failure = Some(message);
        }
    }
}

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(unix)]
mod unix {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use super::super::{login_shell_path, resolve_login_shell, LoginShell, ResolveError};
    use super::{cache, lock, record};

    /// How long one resolve may take, and how long a spawn waits for one.
    const TIMEOUT: Duration = Duration::from_secs(10);

    /// The profile files a resolve reads, below `HOME`.
    const PROFILE_FILES: [&str; 6] = [
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".zshrc",
        ".zprofile",
        ".config/fish/config.fish",
    ];

    /// The modified time and size of each profile file; `None` when it is absent.
    pub(super) type Stamps = Vec<Option<(SystemTime, u64)>>;

    fn stamps() -> Stamps {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        PROFILE_FILES
            .iter()
            .map(|name| {
                let meta = std::fs::metadata(home.as_ref()?.join(name)).ok()?;
                Some((meta.modified().ok()?, meta.len()))
            })
            .collect()
    }

    /// Resolve again when a profile file changed since the last resolve; wait,
    /// up to the timeout, for a resolve that another thread runs.
    pub(super) fn refresh() {
        let now = stamps();
        let claimed = {
            let mut s = lock();
            let claim = !s.running && s.stamps.as_ref() != Some(&now);
            if claim {
                s.running = true;
                s.stamps = Some(now);
            }
            claim
        };
        if claimed {
            off_the_workers(resolve);
        } else {
            off_the_workers(wait);
        }
    }

    fn resolve() {
        let outcome = run().map_err(|e| (reason(&e), e.to_string()));
        record(outcome);
        lock().running = false;
        cache().done.notify_all();
    }

    fn run() -> Result<super::Resolved, ResolveError> {
        let shell = login_shell_path().ok_or(ResolveError::NoShell)?;
        resolve_login_shell(&LoginShell {
            shell,
            program: crate::dispatch::ralphy_exe().into(),
            home: None,
            timeout: TIMEOUT,
        })
    }

    fn reason(e: &ResolveError) -> &'static str {
        match e {
            ResolveError::Timeout => "timeout",
            ResolveError::NoShell => "no_shell",
            ResolveError::ShellFailed(_) => "shell_failed",
            ResolveError::NoMarkers => "no_markers",
        }
    }

    fn wait() {
        let s = lock();
        let waited = cache().done.wait_timeout_while(s, TIMEOUT, |s| s.running);
        // A poisoned lock still holds valid data; the guard is dropped either way.
        drop(waited.unwrap_or_else(std::sync::PoisonError::into_inner));
    }

    /// Run `f`, which may block for the timeout, so that a tokio worker hands
    /// its other tasks to another worker first.
    fn off_the_workers(f: impl FnOnce()) {
        use tokio::runtime::{Handle, RuntimeFlavor};
        match Handle::try_current() {
            Ok(h) if h.runtime_flavor() == RuntimeFlavor::MultiThread => {
                tokio::task::block_in_place(f);
            }
            _ => f(),
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::sync::Mutex;

    use super::super::{read_registry_env, EnvKeys};
    use super::record;

    static KEYS: Mutex<Option<EnvKeys>> = Mutex::new(None);

    /// Read the registry keys again: before each spawn, as Explorer does on a change.
    pub(super) fn refresh() {
        let keys = KEYS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_else(EnvKeys::explorer);
        let outcome = read_registry_env(&keys).map_err(|e| ("registry", e.to_string()));
        record(outcome);
    }

    /// Read `keys` instead of Explorer's: a test points the reader at a scratch key.
    #[doc(hidden)]
    pub fn use_registry_keys(keys: EnvKeys) {
        *KEYS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(keys);
    }
}

#[cfg(windows)]
pub use windows::use_registry_keys;

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::added_names;

    #[test]
    fn only_a_name_the_shell_adds_or_changes_is_listed() {
        let vars = vec![
            (OsString::from("SAME"), OsString::from("1")),
            (OsString::from("NEW"), OsString::from("2")),
            (OsString::from("CHANGED"), OsString::from("3")),
            (OsString::from("SHLVL"), OsString::from("2")),
        ];
        let own = |name: &std::ffi::OsStr| match name.to_str() {
            Some("SAME") => Some(OsString::from("1")),
            Some("CHANGED") => Some(OsString::from("old")),
            _ => None,
        };
        assert_eq!(added_names(&vars, own), ["NEW", "CHANGED"]);
    }
}
