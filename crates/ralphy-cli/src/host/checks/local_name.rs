//! The check that a host saved at a private address can be found by its name
//! when that address changes. It never blocks the pairing.

use super::super::shell::HostOs;
use super::super::ssh::{classify, HostOutput, SshFailure};
use super::{CheckId, CheckStatus, HostCheck};

/// What this computer must change for the name to work on `os`.
fn fix(os: HostOs) -> &'static str {
    match os {
        HostOs::Linux => "Install avahi-daemon on the host, or reserve its address in the router",
        HostOs::Windows => {
            "On the host, allow mDNS in the firewall and set the network as private, \
             or reserve its address in the router"
        }
        HostOs::MacOs => "Reserve the address of the host in the router",
    }
}

/// What happens when the address of a host that fails this check changes.
const LOST: &str = "if the address of this host changes, Ralphy will not find it by itself";

/// The check when the SSH config changes the address or the port of the
/// destination, so the key of the saved address is not known for sure.
pub(crate) fn local_name_configured() -> HostCheck {
    let text = format!(
        "the SSH config changes the address or the port of this host: {LOST}. \
         Write them in the address, as ssh://user@address:port"
    );
    HostCheck::new(CheckId::LocalName, CheckStatus::Warn, text)
}

/// The check when `ssh` could not be started to test the name, for `why`.
pub(crate) fn local_name_untested(name: &str, why: &str) -> HostCheck {
    let text = format!("could not test the name {name}.local: {why}");
    HostCheck::new(CheckId::LocalName, CheckStatus::Warn, text)
}

/// The check from the host's machine `name` (its first label) and the answer
/// of the knock at `<name>.local`. `knocked` is `None` when the name is not
/// one that `ssh` is given.
pub(crate) fn local_name_check(
    os: HostOs,
    name: Option<&str>,
    knocked: Option<&HostOutput>,
) -> HostCheck {
    let lost = LOST;
    let Some(name) = name else {
        let text = format!("could not read the name of the host: {lost}");
        return HostCheck::new(CheckId::LocalName, CheckStatus::Warn, text);
    };
    let text = match knocked.map(classify) {
        Some(None | Some(SshFailure::AuthRefused)) => {
            let text = format!("this computer finds the host by its name, {name}.local");
            return HostCheck::new(CheckId::LocalName, CheckStatus::Pass, text);
        }
        Some(Some(SshFailure::HostKeyUnknown | SshFailure::HostKeyChanged)) => format!(
            "another computer answers at {name}.local: {lost}. Give this host a name of its own"
        ),
        Some(Some(_)) => {
            format!(
                "this computer cannot reach {name}.local: {lost}. {}",
                fix(os)
            )
        }
        None => format!(
            "the name {name} cannot be used on the local network: {lost}. Give this host \
             a name of letters, digits and -"
        ),
    };
    HostCheck::new(CheckId::LocalName, CheckStatus::Warn, text)
}

#[cfg(test)]
mod tests;
