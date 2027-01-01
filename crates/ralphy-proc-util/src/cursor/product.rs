//! Which product `cursor-agent` starts. Cursor's own update can replace the
//! CLI with Grok Build and keep the file name, so only `--version` tells them
//! apart (measured 2027-01-01: `grok 2.0.31 (...)`; the Cursor CLI prints a
//! date, `2026.12.29-c9d2c23`).

use std::path::Path;

/// What the operator reads when `cursor-agent` starts Grok Build.
pub const GROK_BUILD_MSG: &str =
    "`cursor-agent` now starts Grok Build, which Ralphy does not support yet. To go back to the \
     Cursor CLI, run `cursor-agent update --channel cursor`, or select another agent";

/// Refuse a start of `program` when it is Grok Build, where the guard of a
/// Cursor run does not load, or when its version cannot be read. With no
/// program, the caller reports that the CLI is not installed.
pub fn refuse_grok_build(program: Option<&Path>) -> anyhow::Result<()> {
    let Some(program) = program else {
        return Ok(());
    };
    let Some(version) = crate::hook_form::read_version(program, crate::hook_form::CHECK_LIMIT)
    else {
        anyhow::bail!(
            "could not read the version of {}; is the Cursor CLI installed?",
            program.display()
        );
    };
    anyhow::ensure!(!is_grok_build(&version), GROK_BUILD_MSG);
    Ok(())
}

/// Whether `version`, a line of `--version`, is of Grok Build.
pub fn is_grok_build(version: &str) -> bool {
    let product = version.split_whitespace().next().unwrap_or_default();
    product.eq_ignore_ascii_case("grok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_version_line_of_grok_build_is_grok_build() {
        // (the first line of `--version`, Grok Build)
        for (line, grok) in [
            ("grok 2.0.31 (6601fc1d2a9d, public 1.0.122) [unified]", true),
            ("2026.12.29-c9d2c23", false),
            ("", false),
        ] {
            assert_eq!(is_grok_build(line), grok, "{line:?}");
        }
    }

    #[test]
    fn a_program_whose_version_cannot_be_read_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let missing = dir.path().join("cursor-agent");
        let refusal = refuse_grok_build(Some(&missing)).expect_err("no version");
        assert!(refusal.to_string().contains("could not read the version"));
        refuse_grok_build(None).expect("no program: the caller reports it");
    }
}
