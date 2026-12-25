//! What a person reads about a secret or a store key that does not open: its name, the reason
//! and the one action (ADR-0109 D5).

use super::error::{Reason, RecordError, SealedError, StoreKeyError};
use super::secret::Secret;

impl SealedError {
    /// The secret, the reason and the one action, as sentences. A secret that waits for the
    /// store key names the action of the store key.
    pub fn advice(&self) -> String {
        of_secret(&self.secret, &self.reason)
    }
}

pub(super) fn of_secret(secret: &Secret, reason: &Reason) -> String {
    let action = match reason {
        Reason::StoreKey(error) => store_key_action(error),
        Reason::Record(error) => record_action(error),
        // The value can be good in these two: it is replaced only when nothing else helps.
        Reason::Read(_) => replace_last("give this account access to the file", secret),
        Reason::UnknownFormat => replace_last("update Ralphy", secret),
        Reason::NextStoreKey(_) => replace_last(
            "open the store as the account and on the computer that sealed it",
            secret,
        ),
        Reason::LeftInSettings(file) => format!(
            "Remove the token from the file {file} in the Ralphy store, then {}",
            secret.again()
        ),
        Reason::Settings(_) => {
            "Correct that file in the Ralphy store, and start the daemon again".to_owned()
        }
        Reason::Write(error) => return not_written(secret, error),
        Reason::OtherStoreKey | Reason::Damaged | Reason::Plain | Reason::Empty => {
            secret.replacement()
        }
    };
    sentences(&secret.to_string(), &reason.to_string(), &action)
}

pub(super) fn of_store_key(reason: &StoreKeyError) -> String {
    sentences("store key", &reason.to_string(), &store_key_action(reason))
}

fn replace_last(first: &str, secret: &Secret) -> String {
    let last = secret.replacement();
    format!("First {first}, and start the daemon again. Only when that does not help: {last}")
}

fn not_written(secret: &Secret, error: &str) -> String {
    let error = error.trim_end_matches('.');
    format!(
        "The {secret} cannot be written: {error}. Check that the disk has free space and that \
         this account can write in the Ralphy store, then start the daemon again."
    )
}

fn sentences(name: &str, reason: &str, action: &str) -> String {
    let reason = reason.trim_end_matches('.');
    format!("The {name} does not open: {reason}. {action}.")
}

/// The store key can be good here: deleting it would lose every secret. With no record, the next
/// start opens each sealed file and records it again.
fn record_action(error: &RecordError) -> String {
    if error.store_key_absent {
        "The file store-key is missing too: first put it back from a backup. Then stop the daemon, \
         delete the file sealing.json in the Ralphy store, and start the daemon again. With no \
         backup, do the same, then replace each secret, one by one"
    } else {
        "Stop the daemon, delete the file sealing.json in the Ralphy store, and start the daemon \
         again. Keep the file store-key"
    }
    .to_owned()
}

fn store_key_action(reason: &StoreKeyError) -> String {
    const REPAIR: &str = "Open the store as the account and on the computer that sealed it, or \
                          put the file store-key back from a backup, and start the daemon again";
    const START_OVER: &str = "Only when neither is possible: stop the daemon, delete the files \
                              store-key and sealing.json in the Ralphy store, and start the \
                              daemon again. Then replace each secret, one by one";
    match reason {
        StoreKeyError::Record(error) => record_action(error),
        StoreKeyError::Missing
        | StoreKeyError::Damaged
        | StoreKeyError::Mechanism(_)
        | StoreKeyError::Read(_)
        | StoreKeyError::Write(_) => format!("{REPAIR}. {START_OVER}"),
    }
}
