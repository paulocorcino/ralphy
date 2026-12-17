//! Attaching to a session as its single writer, or as a read-only watcher.

use std::sync::Arc;
use std::sync::PoisonError;

use super::super::{EndReason, EvictToken, SessionId};
use super::{replay_and_subscribe, AttachError, Attachment, SessionManager, Writer, WriterClaim};

impl SessionManager {
    /// Attach to an existing session as its single writer, returning a replay
    /// (the screen snapshot) plus a live receiver. Refuses a busy session unless
    /// `takeover`, in which case the incumbent is evicted first.
    ///
    /// EXACTLY-ONCE REPLAY INVARIANT: the replay and `subscribe()` are taken
    /// UNDER the `kept` lock (`replay_and_subscribe`), mirroring the pump,
    /// which holds that same lock across keep+send (`kept::publish`). So every byte
    /// lands in exactly one of {replay, live broadcast} — no gap and no
    /// duplicate at the attach seam.
    pub fn attach(
        self: &Arc<Self>,
        id: SessionId,
        takeover: bool,
    ) -> Result<Attachment, AttachError> {
        self.attach_as(id, takeover, WriterClaim::default(), None)
    }

    /// [`attach`](Self::attach) as `holder`. A busy slot whose writer claimed it
    /// as the SAME holder is reclaimed without `takeover`: the incumbent is this
    /// client's own earlier socket, which a link change left half-open behind a
    /// tunnel (ADR-0051 §9 amendment 2026-09-22). A slot held by anyone else —
    /// or by a writer that named no holder — stays `Busy`.
    ///
    /// `attempt` orders the claims of one holder (ADR-0079 D7): a claim as the
    /// slot's own holder with a LOWER attempt than the writer's and no
    /// `takeover` is a late socket the client already replaced, so it is
    /// `Superseded` and evicts nobody. A `takeover` is the operator's own
    /// choice and always wins; a page reconnect never sends one. When either
    /// side has no attempt, the holder rule above decides alone.
    ///
    /// `since` is the byte count the client's terminal already shows: the
    /// replay is then only the bytes after it, when the ring still has them
    /// all (ADR-0079 D8). See [`Attachment::resume`].
    pub fn attach_as(
        self: &Arc<Self>,
        id: SessionId,
        takeover: bool,
        claim: WriterClaim<'_>,
        since: Option<u64>,
    ) -> Result<Attachment, AttachError> {
        let WriterClaim { holder, attempt } = claim;
        let token = Arc::new(EvictToken::new());
        let sess = {
            // REGISTRATION INVARIANT: the `sessions` lock is held ACROSS the slot
            // claim, and every end (`close`, the pump's EOF) evicts while holding
            // that same lock. Otherwise an end slipping between "this id is live"
            // and "this token is registered" leaves a token nobody ever fires —
            // and that bridge parks forever: `notified` never completes, and
            // `rx.recv()` cannot return `Closed` because the `Attachment` itself
            // keeps `tx` alive, so the browser shows a dead console as live.
            let map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let sess = map.get(&id).cloned().ok_or(AttachError::Unknown)?;
            let mut slot = sess.attached.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = slot.as_ref() {
                let own = holder.is_some() && existing.holder.as_deref() == holder;
                if !takeover
                    && own
                    && matches!(
                        (attempt, existing.attempt),
                        (Some(claim), Some(held)) if claim < held
                    )
                {
                    return Err(AttachError::Superseded);
                }
                if !takeover && !own {
                    return Err(AttachError::Busy);
                }
                // Break the incumbent's bridge loop; its guard-drop will NOT clear
                // this new token (ptr_eq mismatch). `notify_one` (not
                // `notify_waiters`) because each token has exactly ONE waiter and
                // `notify_one` STORES a permit if the incumbent is momentarily not
                // parked (mid-iteration), so the eviction can never be lost.
                existing.token.fire(EndReason::TakenOver);
            }
            *slot = Some(Writer {
                token: Arc::clone(&token),
                holder: holder.map(str::to_owned),
                attempt,
            });
            drop(slot);
            sess
        };
        Ok(Attachment::new(
            replay_and_subscribe(&sess.kept, &sess.tx, since),
            token,
            true,
            sess,
        ))
    }

    /// Attach to an existing session as a READ-ONLY watcher (issue #334): the
    /// same replay and live stream, but the writer slot is untouched, so this
    /// never refuses with `Busy` and never evicts anyone.
    ///
    /// The EXACTLY-ONCE REPLAY INVARIANT of [`attach`] holds for a watcher too.
    /// `since` is read as [`attach_as`] reads it.
    ///
    /// [`attach`]: SessionManager::attach
    /// [`attach_as`]: SessionManager::attach_as
    pub fn watch(
        self: &Arc<Self>,
        id: SessionId,
        since: Option<u64>,
    ) -> Result<Attachment, AttachError> {
        let token = Arc::new(EvictToken::new());
        let sess = {
            // Same REGISTRATION INVARIANT as `attach` — see its comment.
            let map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let sess = map.get(&id).cloned().ok_or(AttachError::Unknown)?;
            sess.watchers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Arc::clone(&token));
            sess
        };
        Ok(Attachment::new(
            replay_and_subscribe(&sess.kept, &sess.tx, since),
            token,
            false,
            sess,
        ))
    }
}
