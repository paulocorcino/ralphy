//! The vault of a checkout: one age file that keeps files and secrets out of git (ADR-0092).

mod access;
mod body;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the capture of the entry verbs calls the model")
)]
mod entries;
mod format;
mod keystore;
mod locate;
mod verbs;

pub(crate) use access::{refusal, VaultCaller};
pub(crate) use locate::checkout_root;
pub(crate) use verbs::{run, VaultVerb};

/// The name of the vault file, at the root of its checkout.
pub(crate) const FILE_NAME: &str = ".ralphy.vault";

#[cfg(test)]
mod tests;
