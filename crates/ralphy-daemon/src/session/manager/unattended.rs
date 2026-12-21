//! The terminal queries of a session that no page writes to (ADR-0083 D9).
//! On Windows a new child does not run before the cursor position query is
//! answered.

use std::sync::PoisonError;

use super::ManagedSession;

/// The most bytes of replies kept while a writer sends nothing.
const KEPT_MOST: usize = 1024;

impl ManagedSession {
    /// Send `replies`, and the ones still kept, to the child, unless a client
    /// holds the writer slot: its own terminal answers, so they are kept in
    /// case it leaves without an answer.
    ///
    /// LOCK ORDER: `attached`, then `unanswered`, then `session`.
    pub(super) fn answer(&self, replies: &[u8]) {
        let slot = self.attached.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = self
            .unanswered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            if kept.len() + replies.len() <= KEPT_MOST {
                kept.extend_from_slice(replies);
            }
            return;
        }
        let mut send = std::mem::take(&mut *kept);
        send.extend_from_slice(replies);
        if send.is_empty() {
            return;
        }
        let sent = self
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(&send);
        if let Err(error) = sent {
            let error = format!("{error:#}");
            tracing::debug!(session = self.info.id, error, "no reply to a query");
        }
    }

    /// The writer sent input, so its terminal answered: forget the replies.
    pub(super) fn writer_answers(&self) {
        self.unanswered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
