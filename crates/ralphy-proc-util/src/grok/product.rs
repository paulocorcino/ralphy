//! Which product a command starts. The Cursor CLI and Grok Build share the
//! file name `cursor-agent`, so only `--version` tells them apart (measured
//! 2027-01-01: `grok 2.0.31 (...)`; the Cursor CLI prints a date,
//! `2026.12.29-c9d2c23`).

use std::path::{Path, PathBuf};

use crate::hook_form::{read_version, CHECK_LIMIT};

/// The oldest Grok Build whose run was measured.
const OLDEST: (u32, u32, u32) = (2, 0, 31);

/// Why a program cannot run as Grok Build.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProductError {
    #[error(
        "could not read the version of {}; run `grok --version` to see if Grok Build works",
        .0.display()
    )]
    Unreadable(PathBuf),
    #[error(
        "{} is the Cursor CLI, which Ralphy does not support any more. Install Grok Build, or \
         select another agent",
        .0.display()
    )]
    CursorCli(PathBuf),
    #[error("Grok Build {0} is too old for Ralphy. Update it to 2.0.31 or later: `grok update`")]
    TooOld(String),
}

/// Check that `program` is a Grok Build that Ralphy can drive.
pub fn check_product(program: &Path) -> Result<(), ProductError> {
    let line = read_version(program, CHECK_LIMIT);
    let line = line.ok_or_else(|| ProductError::Unreadable(program.to_path_buf()))?;
    judge(&line, program)
}

/// [`check_product`] over the line that `--version` printed.
fn judge(line: &str, program: &Path) -> Result<(), ProductError> {
    let mut words = line.split_whitespace();
    if !words
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("grok"))
    {
        return Err(ProductError::CursorCli(program.to_path_buf()));
    }
    let version = words.next().unwrap_or_default();
    match crate::hook_form::parse_claude_version(version) {
        Some(found) if found >= OLDEST => Ok(()),
        _ => Err(ProductError::TooOld(version.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_grok_build_that_was_measured_or_is_newer_passes() {
        let program = Path::new("/bin/cursor-agent");
        let cursor = || Err(ProductError::CursorCli(program.to_path_buf()));
        let old = |text: &str| Err(ProductError::TooOld(text.to_owned()));
        for (line, verdict) in [
            (
                "grok 2.0.31 (6601fc1d2a9d, public 1.0.122) [unified]",
                Ok(()),
            ),
            ("grok 2.1.0", Ok(())),
            ("grok 2.0.30 (abc)", old("2.0.30")),
            ("grok", old("")),
            ("2026.12.29-c9d2c23", cursor()),
        ] {
            assert_eq!(judge(line, program), verdict, "{line:?}");
        }
    }

    #[test]
    fn a_program_whose_version_cannot_be_read_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let missing = dir.path().join("agent-host");
        let refusal = check_product(&missing).expect_err("no version");
        assert_eq!(refusal, ProductError::Unreadable(missing));
    }
}
