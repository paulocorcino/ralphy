//! The place of this process in the order in which Windows ends the programs
//! of a session. A child does not inherit it (measured on Windows 11, build
//! 26300, 2026-12-28).

use std::io;

/// When Windows ends this process, against the programs at the normal level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownLevel {
    /// Before them: it hears of the end while they still run.
    First,
    /// After them: it outlives a shutdown that one of them blocked and the
    /// user cancelled.
    Last,
}

impl ShutdownLevel {
    /// The ends of the range that Windows leaves to applications; the normal
    /// level is 0x280.
    fn value(self) -> u32 {
        match self {
            Self::First => 0x3FF,
            Self::Last => 0x100,
        }
    }
}

/// Give this process the level `level`.
#[expect(unsafe_code, reason = "FFI: SetProcessShutdownParameters")]
pub fn set(level: ShutdownLevel) -> io::Result<()> {
    use windows_sys::Win32::System::Threading::SetProcessShutdownParameters;

    // SAFETY: the call takes two numbers and touches no memory of this process.
    let done = unsafe { SetProcessShutdownParameters(level.value(), 0) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{set, ShutdownLevel};

    #[expect(unsafe_code, reason = "FFI: GetProcessShutdownParameters")]
    fn level_now() -> u32 {
        use windows_sys::Win32::System::Threading::GetProcessShutdownParameters;

        let (mut level, mut flags) = (0, 0);
        // SAFETY: both pointers are to live numbers of this frame.
        let read = unsafe { GetProcessShutdownParameters(&raw mut level, &raw mut flags) };
        assert_ne!(read, 0, "the level is read");
        level
    }

    #[test]
    fn first_is_above_the_level_of_other_programs_and_last_is_below() {
        const NORMAL: u32 = 0x280;
        set(ShutdownLevel::First).expect("the first level");
        assert!(level_now() > NORMAL);
        set(ShutdownLevel::Last).expect("the last level");
        assert!(level_now() < NORMAL);
    }
}
