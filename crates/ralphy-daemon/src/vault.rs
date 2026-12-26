//! The vault of a checkout: one age file that keeps files and secrets out of git (ADR-0092).

mod access;
mod body;
mod capture;
mod changed;
mod cloud;
mod conflict;
mod entries;
mod exclude;
mod format;
mod kept;
mod keystore;
mod locate;
mod outside;
mod password;
mod relay;
mod restore;
mod secrets;
mod uses;
mod verbs;

pub(crate) use access::{
    peer_write_refusal, refusal, ungranted_relay, PeerWrite, Ungranted, VaultCaller,
};
pub(crate) use capture::{full_vaults, start as start_capture, FullVault};
pub(crate) use cloud::schedule::{start as start_cloud_sends, SEND_DELAY};
pub(crate) use cloud::{
    bytes_for_main, record_result, send_for_peer, sends_by_itself, vault_list, ListedState,
    NotRecorded, PeerVault, SendResult, VaultBytes, VaultList, Withheld,
};
pub(crate) use cloud::{
    checkout_of, delete_copy, install_bytes, install_into, list_copies, version_bytes, write_entry,
    CloudCopy, CopyError, EntryContent, EntryRestored, Existing, GivenVersion, InstallError,
    Installed, OpenedCopies, OpenedEntry,
};
pub(crate) use cloud::{send_problems, set_vault_space, vault_space, Problem, SendProblem};
pub(crate) use entries::ENTRY_LIMIT;
pub(crate) use format::SEALED_VAULT_LIMIT;
pub(crate) use kept::{Kept, PeerCheckout};
pub(crate) use locate::checkout_root;
pub(crate) use password::due_checks;
pub(crate) use relay::{
    end_every_checkout, holds as grant_holds, make as make_grant, GRANT_FIELD, GRANT_HEADER,
};
#[cfg(test)]
pub(crate) use verbs::run;
pub(crate) use verbs::{host_name, run_for_the_cli, run_with_cloud, VaultVerb};

/// The host name of a version made by a daemon with no identity.
pub(crate) const NO_IDENTITY_HOST: &str = "host";

/// The name of the vault file, at the root of its checkout.
pub(crate) const FILE_NAME: &str = ".ralphy.vault";

#[cfg(test)]
mod tests;
