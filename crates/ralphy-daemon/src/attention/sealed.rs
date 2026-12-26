//! The request of a secret of the store that does not open (ADR-0109 D5): it names the secret,
//! the reason and the one action that replaces it, and lasts while the failure lasts.

use super::{AttentionRequest, Kind};
use crate::sealed::Closed;

/// The request of `closed`. Nothing here is a secret: the text holds a name and a reason.
pub(crate) fn request(closed: &Closed) -> AttentionRequest {
    let kind = Kind::SecretClosed;
    AttentionRequest {
        id: format!("secret:{}", closed.key()),
        kind,
        vendor: String::new(),
        console: None,
        name: None,
        repo: None,
        run: None,
        issue: None,
        since: closed.since().to_owned(),
        detail: Some(closed.text()),
        dismissable: kind.dismissable(),
    }
}

#[cfg(test)]
mod tests;
