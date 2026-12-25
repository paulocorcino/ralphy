//! An `ssh` that signs in with the peer key (ADR-0110 D4, D5): the options that
//! keep every prompt but one away, and why it did not sign in.

use std::path::Path;

use anyhow::Result;

use super::{serve_asked, Asked, Rule};
use crate::peer::key::{Passphrase, PeerKey};

/// The options of an `ssh` that say what it may ask. With the peer key it may
/// ask for the passphrase; any other `ssh` asks nothing. `ssh` keeps the first
/// value of an option, so no argument before these may set one of them. `ssh` is
/// the program that gets them.
pub fn sign_in_options(ssh: &Path, with_peer_key: bool) -> Vec<String> {
    let options: &[&str] = if with_peer_key {
        &[
            "BatchMode=no",
            "PreferredAuthentications=publickey",
            "NumberOfPasswordPrompts=1",
            "IdentitiesOnly=yes",
            // The operator's config can give the open key to the agent.
            "AddKeysToAgent=no",
            "StrictHostKeyChecking=yes",
        ]
    } else {
        &["BatchMode=yes", "StrictHostKeyChecking=yes"]
    };
    let keychain = with_peer_key && keeps_in_keychain(cfg!(target_os = "macos"), ssh);
    options
        .iter()
        .copied()
        .chain(keychain.then_some("UseKeychain=no"))
        .flat_map(|option| ["-o".to_owned(), option.to_owned()])
        .collect()
}

/// Whether `ssh` is the one of Apple, which can keep a passphrase in the login
/// keychain. Another `ssh` ends on the option `UseKeychain`.
pub(super) fn keeps_in_keychain(on_macos: bool, ssh: &Path) -> bool {
    on_macos && ssh == Path::new("/usr/bin/ssh")
}

/// The answer to the prompt for `key`. A key that an older version made has no
/// passphrase; an empty answer reaches `ssh` as no answer.
pub(crate) fn answer_for(key: &PeerKey) -> &str {
    key.passphrase.as_ref().map_or("", Passphrase::expose)
}

/// Run `run`, a flow that waits for its `ssh`, with the environment that gives
/// that `ssh` the passphrase of `key` once.
pub fn serve_peer_key<T>(
    key: &PeerKey,
    run: impl FnOnce(&[(String, String)]) -> Result<T>,
) -> Result<(T, Asked)> {
    serve_asked(answer_for(key), Rule::peer_key(&key.path), run)
}

/// Why an `ssh` did not sign in with the peer key, when the host accepts the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeyRefused {
    #[error(
        "the SSH key of Ralphy did not open with its passphrase. Delete the file \
         ssh/peer-key.json in the Ralphy store, then add each host that uses this key again"
    )]
    Passphrase,
    #[error(
        "ssh asked for the passphrase of a key and cut the path of the key file, so Ralphy \
         gave no answer. Use a shorter path for the Ralphy store"
    )]
    PathCut,
}

impl KeyRefused {
    /// The reason in what an `ssh` with the key file `key` `asked` and `said`.
    /// `ssh` asks for the passphrase only after the host accepts the public
    /// half, so a sign-in that is refused after the answer is not the host's
    /// refusal of the key.
    pub fn find(key: &Path, asked: &Asked, said: &str) -> Option<KeyRefused> {
        if !is_key_refusal(said) {
            return None;
        }
        if asked.answered {
            return Some(KeyRefused::Passphrase);
        }
        let prompt = asked.unhandled.as_deref()?;
        names_cut_path(prompt, key).then_some(KeyRefused::PathCut)
    }
}

/// Whether `said` has the last line of an `ssh` that signed in with no key. A
/// host that took the key and wants a second factor lists only that one.
fn is_key_refusal(said: &str) -> bool {
    said.split("Permission denied (").skip(1).any(|rest| {
        rest.split(')')
            .next()
            .is_some_and(|methods| methods.split(',').any(|method| method == "publickey"))
    })
}

/// Whether `prompt` names the start of the path of `key`. OpenSSH 8.9, 9.5 and
/// 10.0 cut the path after 100 bytes (measured 2026-12-25). The generation is
/// the end of the path, so a cut path can name more than one file.
fn names_cut_path(prompt: &str, key: &Path) -> bool {
    let whole = key.display().to_string();
    prompt
        .strip_prefix("Enter passphrase for key '")
        .and_then(|rest| rest.strip_suffix("':"))
        // The cut can be inside a character.
        .map(|named| named.trim_end_matches(char::REPLACEMENT_CHARACTER))
        .is_some_and(|named| {
            !named.is_empty() && named.len() < whole.len() && whole.starts_with(named)
        })
}
