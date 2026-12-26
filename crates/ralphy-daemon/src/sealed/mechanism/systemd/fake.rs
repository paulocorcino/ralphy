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

pub(in crate::sealed::mechanism) struct Installed;

impl Drop for Installed {
    fn drop(&mut self) {
        CURRENT.with(|current| current.replace(None));
    }
}

/// The fake program, which is built in a folder above the test binary.
pub(super) fn program() -> PathBuf {
    let name = format!("creds_test_child{}", std::env::consts::EXE_SUFFIX);
    let tests = std::env::current_exe().unwrap();
    let found = tests.ancestors().skip(1).map(|folder| folder.join(&name));
    found
        .into_iter()
        .find(|path| path.is_file())
        .expect("the fake program is built")
}

/// A `systemd-creds` that works, on a computer with no TPM.
pub(in crate::sealed::mechanism) fn install() -> Installed {
    let fake = Fake {
        program: program(),
        modes: Vec::new(),
        limit: Duration::from_secs(60),
        machine: Ok(()),
    };
    fake.install()
}

pub(super) fn current() -> Option<Fake> {
    CURRENT.with(|current| current.borrow().clone())
}
