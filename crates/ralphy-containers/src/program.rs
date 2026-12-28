//! The command-line programs of the engines (ADR-0105 D15): a shell in a
//! container is one of them, in a console.

use std::ffi::OsString;

use crate::{EngineKind, TunnelCommand};

/// The programs that are on this machine.
#[derive(Debug, Clone, Default)]
pub struct Programs(Vec<(&'static str, TunnelCommand)>);

impl Programs {
    /// The same programs, and `program` as the one of `kind`.
    #[must_use]
    pub fn with(mut self, kind: EngineKind, program: TunnelCommand) -> Self {
        self.0.push((kind.program(), program));
        self
    }

    /// Reads the `PATH`: it can block. The program is the found file, because
    /// Docker Desktop has a shell script `docker` beside `docker.exe`.
    pub(crate) fn of_this_machine() -> Self {
        let located = ["docker", "podman", "wslc"].into_iter().filter_map(|name| {
            let program = ralphy_proc_util::locate_program(name)?;
            Some((name, TunnelCommand::new(program, Vec::<OsString>::new())))
        });
        Self(located.collect())
    }

    pub(crate) fn of(&self, kind: EngineKind) -> Option<&TunnelCommand> {
        let mut programs = self.0.iter();
        let (_, program) = programs.find(|(name, _)| *name == kind.program())?;
        Some(program)
    }
}
