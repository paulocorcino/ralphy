//! What the policy of a store is with the required login off, asked before the change.

use std::path::Path;

use anyhow::Result;

use super::super::policy;
use super::{requirements_in, AuthPolicy, AuthState, Credentials, Requirements};
use crate::auth::has_public_name_in;

/// What keeps the login on when the required login is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LoginKeeper {
    /// A daemon with a public name always requires a login (ADR-0032 V2).
    PublicName,
    /// The bind, or `require-token`, asks for the access token, and the app is linked.
    AccessToken,
}

impl LoginKeeper {
    /// Why a request to turn the login off is refused.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            LoginKeeper::PublicName => {
                "this daemon has a public name, so the login stays on. To remove the name, run \
                 `ralphy daemon install --no-allowed-host` on its computer"
            }
            LoginKeeper::AccessToken => {
                "this daemon asks for its access token, so the login stays on"
            }
        }
    }
}

impl AuthState {
    /// Whether no browser can open this daemon after the authenticator app of the store `dir` is
    /// removed. A store that does not read counts as yes: the page then warns.
    pub(crate) fn app_removal_locks_out(&self, dir: &Path) -> bool {
        self.policy_without_app(dir).map_or_else(
            |e| {
                let error = format!("{e:#}");
                tracing::warn!(
                    error,
                    "the policy without the authenticator app is not known"
                );
                true
            },
            |policy| !policy.admits_a_browser(),
        )
    }

    /// What keeps the login of the store `dir` on after the required login is turned off; `None`
    /// when that turns the login off. A store that does not read keeps it: the live policy stays.
    pub(crate) fn login_kept_by(&self, dir: &Path) -> Option<LoginKeeper> {
        if has_public_name_in(dir) {
            return Some(LoginKeeper::PublicName);
        }
        match self.policy_with_login_off(dir) {
            Ok(AuthPolicy::Session(_)) => Some(LoginKeeper::AccessToken),
            Ok(AuthPolicy::Localhost | AuthPolicy::Bearer(_) | AuthPolicy::Closed) => None,
            Err(e) => {
                let error = format!("{e:#}");
                tracing::warn!(error, "the policy with the login off is not known");
                Some(LoginKeeper::AccessToken)
            }
        }
    }

    /// The policy of the store `dir` with no seed. The removal turns the required login off too.
    fn policy_without_app(&self, dir: &Path) -> Result<AuthPolicy> {
        let (credentials, require) = self.inputs_with_login_off(dir)?;
        let credentials = Credentials {
            totp: None,
            ..credentials
        };
        policy::compute_policy_with(self.bind_ip, credentials, require, self.shared())
    }

    fn policy_with_login_off(&self, dir: &Path) -> Result<AuthPolicy> {
        let (credentials, require) = self.inputs_with_login_off(dir)?;
        policy::compute_policy_with(self.bind_ip, credentials, require, self.shared())
    }

    fn inputs_with_login_off(&self, dir: &Path) -> Result<(Credentials, Requirements)> {
        let require = Requirements {
            login: false,
            ..requirements_in(dir)?
        };
        Ok((self.credentials_in(dir, require)?, require))
    }
}
