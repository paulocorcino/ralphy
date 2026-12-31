//! What the policy of a store is with the required login off, asked before the change.

use std::path::Path;

use anyhow::Result;

use super::super::policy;
use super::{requirements_in, AuthPolicy, AuthState, Credentials, Requirements};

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

    /// The policy of the store `dir` with no seed. The removal turns the required login off too.
    fn policy_without_app(&self, dir: &Path) -> Result<AuthPolicy> {
        let require = Requirements {
            login: false,
            ..requirements_in(dir)?
        };
        let credentials = Credentials {
            totp: None,
            ..self.credentials_in(dir, require)?
        };
        policy::compute_policy_with(self.bind_ip, credentials, require, self.shared())
    }
}
