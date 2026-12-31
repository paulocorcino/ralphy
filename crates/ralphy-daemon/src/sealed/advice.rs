//! What a person reads about a secret or a store key that does not open: its name, the reason
//! and the one action (ADR-0109 D5).

use super::error::{Reason, RecordError, SealedError, StoreKeyError, WindowsAccountError};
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
        // The value can be good in these: it is replaced only when nothing else helps.
        Reason::Read(_) => replace_last("check that this account can read the file", secret),
        Reason::UnknownFormat | Reason::NextStoreKey(StoreKeyError::Damaged) => {
            replace_last("update Ralphy", secret)
        }
        Reason::NextStoreKey(error) => format!(
            "First {}. When that does not help, open the store as the \
             account and on the computer that sealed it. Only when that does not help: {}",
            start_again(error),
            secret.replacement()
        ),
        Reason::OtherStoreKey => replace_last(
            "put the file store-key that sealed it back, if you have a copy of it, after you \
             keep a copy of the one that is there now",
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
        Reason::Damaged | Reason::Plain | Reason::Empty => secret.replacement(),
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

const CHECK_THE_DISK: &str = "Check that the disk has free space and that this account can write \
                              in the Ralphy store, then start the daemon again";

fn not_written(secret: &Secret, error: &str) -> String {
    let error = error.trim_end_matches('.');
    format!("The {secret} cannot be written: {error}. {CHECK_THE_DISK}.")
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

/// The key on the disk can be the good one in each case where its file is there: no step writes
/// over it or deletes it before a copy exists. After a move up, a backup holds the old key.
fn store_key_action(reason: &StoreKeyError) -> String {
    const LATER: &str = "When that does not help, open the store as the account and on the \
                         computer that sealed it. If you have a backup of the file store-key, \
                         first keep a copy of the one that is there now, then put the backup in \
                         its place, and start the daemon again. Only when nothing helps: stop \
                         the daemon, move the files store-key and sealing.json from the Ralphy \
                         store to another folder, and start the daemon again. Then replace each \
                         secret, one by one";
    match reason {
        StoreKeyError::Record(error) => record_action(error),
        StoreKeyError::Missing => {
            "First put the file store-key back from a backup, and start the daemon again. Only \
             when there is no backup: stop the daemon, delete the file sealing.json in the Ralphy \
             store, and start the daemon again. Then replace each secret, one by one"
                .to_owned()
        }
        StoreKeyError::Damaged => {
            format!("First update Ralphy, and start the daemon again. {LATER}")
        }
        StoreKeyError::Mechanism(_) | StoreKeyError::WindowsAccount(_) | StoreKeyError::Read(_) => {
            format!("First {}. {LATER}", start_again(reason))
        }
        StoreKeyError::Write(_) => CHECK_THE_DISK.to_owned(),
    }
}

/// The first thing to do when the store key does not open and its file is good.
fn start_again(reason: &StoreKeyError) -> &'static str {
    match reason {
        StoreKeyError::WindowsAccount(WindowsAccountError::Refused(_)) => {
            "start the Ralphy daemon on Windows once, or update Ralphy on Windows, and start this \
             daemon again"
        }
        StoreKeyError::WindowsAccount(_) => {
            "wait some minutes: a running daemon tries again by itself. If it stays so, start the \
             Ralphy daemon on Windows once, or update Ralphy on Windows"
        }
        StoreKeyError::Missing
        | StoreKeyError::Damaged
        | StoreKeyError::Mechanism(_)
        | StoreKeyError::Record(_)
        | StoreKeyError::Read(_)
        | StoreKeyError::Write(_) => "start the daemon again",
    }
}
