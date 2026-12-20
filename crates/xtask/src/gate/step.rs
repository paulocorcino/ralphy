//! The model of one step of the local gate. The ratchets compile this file
//! too, beside `steps.rs`.

/// One check that the gate runs.
pub(super) struct Step {
    /// The short name the table prints, and the name of the log file.
    pub name: &'static str,
    /// The names of the CI steps this step is the local form of.
    pub ci: &'static [&'static str],
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub env: &'static [(&'static str, &'static str)],
    /// A program that must be on `PATH` besides `program`: the binary of a
    /// cargo subcommand, which cargo reports as an error, not as missing.
    pub needs: Option<&'static str>,
    /// Whether `--fast` runs it.
    pub runs: Runs,
    pub when_absent: Absent,
}

/// What a step whose tool is not on `PATH` comes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Absent {
    Fails,
    /// An optional tool: the row says so, and the gate still passes.
    Skips,
}

/// When a step runs: in every gate, or only in a full or a `--fast` one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Runs {
    Always,
    /// The workspace tests and the doctests: `--fast` skips them.
    FullOnly,
    /// A quick part of a full-only step, so `--fast` still runs it.
    FastOnly,
}

impl Runs {
    /// Whether a gate with `fast` set runs a step of this kind.
    pub(super) fn in_gate(self, fast: bool) -> bool {
        match self {
            Self::Always => true,
            Self::FullOnly => !fast,
            Self::FastOnly => fast,
        }
    }
}

pub(super) const fn step(
    name: &'static str,
    ci: &'static [&'static str],
    program: &'static str,
    args: &'static [&'static str],
) -> Step {
    Step {
        name,
        ci,
        program,
        args,
        env: &[],
        needs: None,
        runs: Runs::Always,
        when_absent: Absent::Fails,
    }
}
