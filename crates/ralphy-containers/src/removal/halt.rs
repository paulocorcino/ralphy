//! Why a removal begins no new step (ADR-0105 D10).

use super::KeptWhy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// The operator stopped the removal: a container that was asked to stop still goes.
    Cancelled,
    /// The process stops: what runs has little time to end.
    Ending,
}

/// Asked before each step.
pub type HaltNow<'a> = &'a (dyn Fn() -> Option<Halt> + Sync);

impl From<Halt> for KeptWhy {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Cancelled => Self::Cancelled,
            Halt::Ending => Self::Stopping,
        }
    }
}
