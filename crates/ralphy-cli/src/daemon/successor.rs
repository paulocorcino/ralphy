//! The daemon that an update ends, and the one it starts in its place (ADR-0056 §13).

use std::cell::RefCell;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Child;

use anyhow::Result;
use ralphy_daemon::autostart::UNIT_NAME;
use ralphy_daemon::update_record::Before;

use super::restart::{self, service};
use super::{about, describe, locate, start, stop};

/// The daemon of one store, before and after its binary changes.
pub(crate) struct Successor {
    store: PathBuf,
    port: u16,
    address: SocketAddr,
    args: Vec<String>,
    /// The systemd unit ran the daemon, so it runs the next one too.
    by_unit: bool,
    /// The last daemon this process started: one that fails before it records its pid is
    /// ended by this handle.
    started: RefCell<Option<Child>>,
}

/// What ran on `store` when the update began.
pub(crate) fn before(store: &Path) -> Before {
    let program = describe::own_daemon_alive(store)
        .then(|| ralphy_daemon::pidfile::read_exe_in(store))
        .flatten();
    let autostart = ralphy_daemon::autostart::status().map_or_else(
        |e| {
            tracing::warn!(error = %format!("{e:#}"), "could not read the daemon autostart");
            false
        },
        |status| status.registered,
    );
    Before {
        program,
        args: ralphy_daemon::pidfile::read_args_in(store),
        autostart,
    }
}

/// Whether the systemd unit runs the daemon of `store`. What that unit starts ends with it.
pub(crate) fn unit_runs(store: &Path) -> bool {
    let recorded = ralphy_daemon::pidfile::read_in(store);
    recorded.is_some() && recorded == service::systemd_main_pid()
}

/// Let `program` start at sign-in. Only a program itself can write the entry that starts it.
pub(crate) fn register(program: &Path) -> Result<()> {
    let program = program.display().to_string();
    service::run_command(&[program, "daemon".to_owned(), "install".to_owned()])
}

/// Add the tray of `program` to the menu, and to the login when the person did not turn it off.
pub(crate) fn install_tray(program: &Path) -> Result<()> {
    let program = program.display().to_string();
    service::run_command(&[program, "tray".to_owned(), "install".to_owned()])
}

impl Successor {
    /// Read while the old daemon still runs: its stop clears what this reads.
    pub(crate) fn of(store: &Path) -> Successor {
        let port = locate::daemon_port(store);
        Successor {
            store: store.to_path_buf(),
            port,
            address: locate::daemon_address(store, port),
            args: restart::effective(&ralphy_daemon::pidfile::read_args_in(store)),
            by_unit: unit_runs(store),
            started: RefCell::new(None),
        }
    }

    /// End the daemon through its owner, and wait until its port is free.
    pub(crate) fn stop(&self) -> Result<()> {
        let stopped = stop::stop_through_owner(&self.store);
        if self.by_unit {
            // A daemon that failed at its start is not the recorded one: systemd still starts
            // it again, or refuses any start after five of them.
            for verb in ["stop", "reset-failed"] {
                let argv = ["systemctl", "--user", verb, UNIT_NAME].map(str::to_owned);
                if let Err(e) = service::run_command(&argv) {
                    tracing::debug!(error = %format!("{e:#}"), "the unit was not reset");
                }
            }
        }
        self.end_started();
        stopped?;
        if !restart::wait_for_port(self.address) {
            // Another account can hold it: this daemon then serves only its socket.
            tracing::warn!(port = self.port, "the port of the daemon is still in use");
        }
        Ok(())
    }

    /// Whether a daemon of the store runs, also one that does not answer.
    pub(crate) fn runs(&self) -> bool {
        describe::own_daemon_alive(&self.store)
    }

    /// Whether the daemon that this process started ended. One that a service manager started
    /// is not known here.
    pub(crate) fn has_ended(&self) -> bool {
        let mut started = self.started.borrow_mut();
        let ended = started.as_mut().map(Child::try_wait);
        matches!(ended, Some(Ok(Some(_))))
    }

    fn end_started(&self) {
        let Some(mut child) = self.started.borrow_mut().take() else {
            return;
        };
        if let Ok(Some(_ended)) = child.try_wait() {
            return;
        }
        if let Err(e) = child.kill().and_then(|()| child.wait()) {
            tracing::warn!(pid = child.id(), error = %e, "could not end the new daemon");
        }
    }

    /// Start `program` as the daemon, the way the old one was started.
    pub(crate) fn start(&self, program: &Path) -> Result<()> {
        let spawn = || {
            let child = restart::spawn_detached(program, &self.args, &self.store)?;
            *self.started.borrow_mut() = Some(child);
            Ok(())
        };
        if cfg!(target_os = "linux") && !self.by_unit {
            return spawn();
        }
        start::start_by_owner(&self.store, &spawn)
    }

    /// The version that the daemon of the store answers with; `None` while it does not answer.
    pub(crate) fn version(&self) -> Option<String> {
        if !describe::own_daemon_alive(&self.store) {
            return None;
        }
        about::version(&self.store, self.port)
            .inspect_err(|e| tracing::debug!(error = %format!("{e:#}"), "no version yet"))
            .ok()
    }
}
