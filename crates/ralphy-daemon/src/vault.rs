//! The vault of a checkout: one age file that keeps files and secrets out of git (ADR-0092).

mod access;
mod body;
mod format;
mod keystore;
mod locate;
mod password;
mod verbs;

pub(crate) use access::{refusal, VaultCaller};
pub(crate) use locate::checkout_root;
pub(crate) use password::due_checks;
pub(crate) use verbs::{run, VaultVerb};

/// The name of the vault file, at the root of its checkout.
pub(crate) const FILE_NAME: &str = ".ralphy.vault";

#[cfg(test)]
mod tests;
