//! The sign-in of Grok Build (ADR-0114 D12): a check with no model call, and
//! the vendor's error when a call starts signed out.

use std::time::Duration;

use ralphy_proc_util::grok::ProductError;

use crate::command::Install;

/// What the operator reads when Grok Build is not signed in.
pub const GROK_AUTH_ERROR_MSG: &str =
    "Grok Build is not signed in. Run `grok login`, then start again";

/// How long the sign-in check may take.
const CHECK_LIMIT: Duration = Duration::from_secs(30);

/// Whether the log of a call ends with the sign-in error.
pub(crate) fn is_auth_error(log: &str) -> bool {
    crate::outcome::vendor_error(log).is_some_and(|error| error.starts_with("Not signed in"))
}

/// What the sign-in check says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrokLogin {
    LoggedIn,
    /// Signed out, or the check did not run.
    LoggedOut,
    /// The program is not a Grok Build that Ralphy can drive.
    NotSupported(ProductError),
}

/// Whether the text of `grok models` is of a signed-in account. The header
/// alone is no proof: a signed-out call prints it too, and exits 0 (measured
/// with 2.0.31).
fn lists_models(text: &str) -> bool {
    let has = |line: &str| text.lines().any(|found| found.trim().starts_with(line));
    has("Available models:") && !has("You are not authenticated")
}

/// Ask Grok Build if the sign-in works in the home of a run, so the path to the
/// operator's sign-in file is checked too.
pub fn probe_grok_login() -> GrokLogin {
    match Install::of_this_computer() {
        Ok(install) => login_of(&install),
        Err(e) => {
            tracing::warn!("grok: the sign-in check did not run: {e:#}");
            GrokLogin::LoggedOut
        }
    }
}

/// [`probe_grok_login`] of `install`.
pub(crate) fn login_of(install: &Install) -> GrokLogin {
    if let Err(e) = ralphy_proc_util::grok::check_product(&install.program) {
        return GrokLogin::NotSupported(e);
    }
    match model_list(install) {
        Ok(text) if lists_models(&text) => GrokLogin::LoggedIn,
        Ok(_) => GrokLogin::LoggedOut,
        Err(e) => {
            tracing::warn!("grok: the sign-in check did not run: {e:#}");
            GrokLogin::LoggedOut
        }
    }
}

/// The text of `grok models` in the owned home, from a folder outside any repo.
fn model_list(install: &Install) -> anyhow::Result<String> {
    std::fs::create_dir_all(&install.home)?;
    let mut cmd = crate::command::isolated(install, &install.home);
    cmd.arg("models");
    let out = ralphy_adapter_support::run_headless(cmd, "", CHECK_LIMIT)?;
    Ok(out.stdout)
}

/// The models `grok models` lists, as it prints them.
pub fn list_models() -> anyhow::Result<String> {
    let install = Install::of_this_computer()?;
    ralphy_proc_util::grok::check_product(&install.program)?;
    let text = model_list(&install)?;
    anyhow::ensure!(lists_models(&text), GROK_AUTH_ERROR_MSG);
    Ok(text)
}

/// A finalized plan is used again with no call, so a signed-out operator would
/// not hear it until the work starts. `Some` is the reason to stop.
pub(crate) fn resume_requires_login(
    finalized: bool,
    login: impl FnOnce() -> GrokLogin,
) -> Option<String> {
    if !finalized {
        return None;
    }
    match login() {
        GrokLogin::LoggedIn => None,
        GrokLogin::LoggedOut => Some(GROK_AUTH_ERROR_MSG.to_owned()),
        GrokLogin::NotSupported(e) => Some(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNED_IN: &str = "You are logged in with cursor.com.\n\nDefault model: grok-4.7\n\n\
                             Available models:\n  - default\n  * grok-4.7 (default)\n";
    const SIGNED_OUT: &str = "You are not authenticated.\n\nDefault model: default\n\n\
                              Available models:\n  * default (default)\n";

    #[test]
    fn a_signed_out_list_has_the_header_too_and_is_not_a_sign_in() {
        assert!(lists_models(SIGNED_IN));
        assert!(!lists_models(SIGNED_OUT));
        assert!(!lists_models(""));
    }

    #[test]
    fn only_the_vendors_own_error_line_is_a_sign_in_error() {
        let error = "Error: Not signed in. To authenticate without a browser, run:\n  grok login";
        assert!(is_auth_error(error));
        let quoted = r#"{"type":"assistant","text":"Error: Not signed in."}"#;
        assert!(!is_auth_error(quoted));
    }

    #[test]
    fn a_plan_is_used_again_only_with_a_sign_in() {
        let never = || -> GrokLogin { panic!("a new plan is not checked") };
        assert_eq!(resume_requires_login(false, never), None);
        assert_eq!(resume_requires_login(true, || GrokLogin::LoggedIn), None);
        let stop = resume_requires_login(true, || GrokLogin::LoggedOut);
        assert_eq!(stop.as_deref(), Some(GROK_AUTH_ERROR_MSG));
    }
}
