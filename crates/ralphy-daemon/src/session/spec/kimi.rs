//! The Kimi console's environment: the home Ralphy owns, with the status hooks
//! in it (ADR-0085 F6).

use std::ffi::OsString;
use std::path::PathBuf;

use super::SessionSpec;

/// The dim first line of a console with no sign-in yet.
pub(super) const SIGN_IN_NOTICE: &str = concat!(
    "\x1b[2m",
    "Kimi has its own sign-in for these consoles. Type /login one time.",
    "\x1b[0m\r\n",
);

/// The Kimi part of [`spec_with_status`](super::spec_with_status): the owned
/// home, and `RALPHY_STATUS_FILE` for the hooks the route wrote into it. The
/// route refuses the launch before this when the home cannot be prepared.
pub(super) fn add_kimi_launch(
    spec: &mut SessionSpec,
    status: Option<crate::agent_state::StatusFiles>,
) {
    if !add_owned_home(spec, ralphy_proc_util::kimi::owned_home()) {
        return;
    }
    let Some(files) = status else {
        return;
    };
    match files.create_status() {
        Ok(()) => super::tail_status_file(spec, files),
        Err(e) => tracing::warn!(error = %e, "could not write the console's agent-state file"),
    }
}

/// Give `spec` the owned home, or no program when there is none. `false` when
/// the console cannot start.
fn add_owned_home(spec: &mut SessionSpec, home: anyhow::Result<PathBuf>) -> bool {
    match home {
        Ok(home) => add_home(spec, home),
        Err(e) => {
            tracing::error!(error = %format!("{e:#}"), "no owned home for a Kimi console");
            spec.program = OsString::new();
            return false;
        }
    }
    true
}

fn add_home(spec: &mut SessionSpec, home: PathBuf) {
    if !ralphy_proc_util::kimi::signed_in(&home) {
        spec.start_notice = Some(SIGN_IN_NOTICE.to_owned());
    }
    spec.env.push((
        OsString::from(ralphy_proc_util::kimi::HOME_ENV),
        home.into_os_string(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> SessionSpec {
        crate::session::spec_for(
            crate::session::Agent::Cursor,
            std::path::Path::new("."),
            PathBuf::from("."),
            "o/r",
            (24, 80),
        )
    }

    #[test]
    fn the_console_gets_the_home_and_a_sign_in_line_until_one_is_there() {
        let home = tempfile::tempdir().unwrap();
        let mut first = spec();
        add_home(&mut first, home.path().to_path_buf());
        let named = first.env.iter().find(|(key, _)| key == "KIMI_CODE_HOME");
        assert_eq!(
            named.map(|(_, value)| value),
            Some(&home.path().as_os_str().to_owned())
        );
        assert_eq!(first.start_notice.as_deref(), Some(SIGN_IN_NOTICE));
        std::fs::create_dir(home.path().join("credentials")).unwrap();
        std::fs::write(home.path().join("credentials").join("kimi-code.json"), "{}").unwrap();
        let mut signed = spec();
        add_home(&mut signed, home.path().to_path_buf());
        assert_eq!(signed.start_notice, None);
    }

    #[test]
    fn a_console_with_no_owned_home_has_no_program() {
        let mut spec = spec();
        assert!(!add_owned_home(&mut spec, Err(anyhow::anyhow!("no home"))));
        assert!(spec.program.is_empty());
        assert!(!spec.env.iter().any(|(key, _)| key == "KIMI_CODE_HOME"));
    }
}
