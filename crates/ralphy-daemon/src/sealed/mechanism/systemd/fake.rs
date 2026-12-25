//! The program that a test of this thread runs in place of `systemd-creds`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Fake {
    pub(super) program: PathBuf,
    /// The words that the fake reads before the arguments of `systemd-creds`.
    pub(super) modes: Vec<String>,
    pub(super) limit: Duration,
    /// What the check of the machine id says.
    pub(super) machine: Result<(), String>,
}

thread_local! {
    static CURRENT: RefCell<Option<Fake>> = const { RefCell::new(None) };
}

impl Fake {
    /// The command; the program of the fake is absent when its path is not a file.
    pub(super) fn command(&self) -> Result<Command, String> {
        if !self.program.is_file() {
            return Err("systemd-creds is not on this system".to_owned());
        }
        let mut command = Command::new(&self.program);
        command.args(&self.modes);
        Ok(command)
    }

    /// Makes this thread run the fake; the guard puts the real lookup back.
    pub(super) fn install(self) -> Installed {
        CURRENT.with(|current| current.replace(Some(self)));
        Installed
    }
}

pub(super) struct Installed;

impl Drop for Installed {
    fn drop(&mut self) {
        CURRENT.with(|current| current.replace(None));
    }
}

pub(super) fn current() -> Option<Fake> {
    CURRENT.with(|current| current.borrow().clone())
}
