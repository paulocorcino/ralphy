//! The output pump of one session: the task that drains the child's bytes and
//! ends the session when the child exits.

use std::sync::PoisonError;
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use tokio::sync::broadcast;
use tokio::sync::mpsc::UnboundedReceiver;

use super::kept::publish;
use super::{ephemeral, notify, tell_ended, worktree_origin, ManagedSession, SessionManager};
use crate::audit::{self, Actor, Audit, Event, EventKind};
use crate::session::{ConsoleEnd, Session, SessionInfo};

/// The output pump for one session: drain the child's output, keep it (the ring
/// and the screen) AND send it to the live broadcast — both in [`publish`], which
/// holds the EXACTLY-ONCE REPLAY INVARIANT — and remove the session on child EOF.
/// Spawned on the tokio runtime; the `Weak` avoids a manager↔pump reference
/// cycle.
pub(super) fn start_pump(
    sess: Arc<ManagedSession>,
    manager: Weak<SessionManager>,
    mut output: UnboundedReceiver<Vec<u8>>,
    changes: broadcast::Sender<()>,
) {
    tokio::spawn(async move {
        // Poll for a self-exited child alongside draining output: ConPTY does not
        // EOF the reader on child death (only on master drop), so without this a
        // child that exits on its own (e.g. `quit`) would leak its session forever
        // on Windows. On exit, `close()` drops the master → the reader EOFs → the
        // loop below ends. On Unix the reader EOFs directly and the tick is moot.
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                chunk = output.recv() => match chunk {
                    Some(chunk) => on_chunk(&sess, chunk),
                    None => break, // reader EOF (child exited + master dropped)
                },
                _ = tick.tick() => {
                    on_tick(&sess, &changes);
                    keep_conversation(&sess, &manager);
                }
            }
        }
        let end = settle_end(&sess).await;
        retire(&sess, &manager, &changes, end);
        ephemeral::finish(&sess, &manager).await;
    });
}

/// One chunk of output: the first one ends the session's start (ADR-0083 D12).
fn on_chunk(sess: &ManagedSession, chunk: Vec<u8>) {
    sess.started
        .send_if_modified(|seen| !std::mem::replace(seen, true));
    let replies = publish(&sess.kept, &sess.tx, chunk);
    sess.answer(&replies);
}

/// How many times, and how often, the pump looks for the exit of a child
/// whose output ended: on Unix the reader can reach EOF a moment before the
/// child can be waited on.
const SETTLE_POLLS: u32 = 50;
const SETTLE_EVERY: std::time::Duration = std::time::Duration::from_millis(20);

/// How the console ended, once its output did.
async fn settle_end(sess: &ManagedSession) -> ConsoleEnd {
    for _ in 0..SETTLE_POLLS {
        if lock_session(sess).has_exited() {
            break;
        }
        tokio::time::sleep(SETTLE_EVERY).await;
    }
    lock_session(sess).end()
}

fn lock_session(sess: &ManagedSession) -> std::sync::MutexGuard<'_, Session> {
    sess.session.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SessionManager {
    /// This manager, writing each console's end to `audit`.
    pub(crate) fn with_audit(mut self, audit: Arc<Audit>) -> Self {
        self.audit = Some(audit);
        self
    }
}

/// Write the `console_end` line of the console `info` (ADR-0074): one for
/// each launch, as [`retire`] runs once for each.
fn record_end(audit: &Audit, info: &SessionInfo, end: ConsoleEnd) {
    let mut event = Event::new(EventKind::ConsoleEnd, None, Actor::Unknown);
    event.session = Some(info.id);
    event.repo = Some(audit::clip(&info.repo));
    event.exit_code = end.exit_code;
    event.cause = Some(end.cause.as_wire());
    audit.record(&event);
}

/// One tick of the pump: fold what the hooks appended, and close a child that
/// exited on its own.
fn on_tick(sess: &ManagedSession, changes: &broadcast::Sender<()>) {
    // The agent-state tail rides the same tick (ADR-0059 §5).
    let start_failure = crate::agent_state::start_check_failure();
    if sess.poll_status(SystemTime::now(), start_failure.as_deref()) {
        notify(changes);
    }
    resync_on_turn(sess);
    // One lock spanning the check + close so a client write/resize
    // cannot interleave between them.
    let mut session = sess.session.lock().unwrap_or_else(PoisonError::into_inner);
    if session.has_exited() {
        // Drops the master → the reader drains then EOFs → break.
        session.close();
    }
}

/// Reads the console's members again when its agent's turn started or ended
/// (ADR-0088 D6, amended 2026-11-16): without a job, no event names a child.
fn resync_on_turn(sess: &ManagedSession) {
    let moved = sess
        .agent_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take_turn_moved();
    if let Some(registry) = sess.registry.as_ref().filter(|_| moved) {
        let (registry, id) = (Arc::clone(registry), sess.info.id);
        drop(tokio::task::spawn_blocking(move || registry.resync(id)));
    }
}

/// Write the console's conversation to the custody record when it changed.
fn keep_conversation(sess: &ManagedSession, manager: &Weak<SessionManager>) {
    let moved = sess
        .agent_status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take_conversation_moved();
    if let (Some(conversation), Some(manager)) = (moved, manager.upgrade()) {
        manager
            .custody
            .record_conversation(sess.info.id, conversation);
    }
}

impl ManagedSession {
    /// Read the lines the hooks appended since the last tick, then fold them
    /// into the agent state at `now` (`AgentStatus::on_tick`). The file is
    /// read before the state is locked, so an input never waits on the read.
    /// The pump is the one reader of the tail. Returns whether the state the
    /// list shows changed; `false` for a console without hooks.
    pub(super) fn poll_status(&self, now: SystemTime, start_failure: Option<&str>) -> bool {
        let Some(status) = &self.status else {
            return false;
        };
        let lines = status
            .tail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read_lines();
        let outside = status.open.as_ref().is_some_and(|open| {
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            open.outside(&lines, now)
        });
        let mut state = self
            .agent_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.set_outside(outside);
        state.on_tick(&lines, now, start_failure)
    }
}

/// The end of a session whose child reached EOF: its hook files go, it leaves
/// the list, every client attached to it is told, the trees it made are
/// recorded, and the audit log gets its `end`.
fn retire(
    sess: &ManagedSession,
    manager: &Weak<SessionManager>,
    changes: &broadcast::Sender<()>,
    end: ConsoleEnd,
) {
    worktree_origin::console_ended(&sess.info);
    if let Some(registry) = &sess.registry {
        registry.remove(sess.info.id);
    }
    // The last lines: a prompt sent just before the end makes a conversation.
    sess.poll_status(SystemTime::now(), None);
    keep_conversation(sess, manager);
    // The hooks' files go with the session (§6: never persisted). The tail's
    // open handle goes first: Windows keeps the name of an open file.
    if let Some(status) = &sess.status {
        status
            .tail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        status.files.remove();
    }
    // Child EOF: a session ends besides `close` only when its child exits
    // (issue #166). Remove it from the list, then evict any attached client so
    // its bridge loop ends and the browser sees the session close.
    match manager.upgrade() {
        // Removal and eviction under ONE `sessions` guard — see `attach`'s
        // REGISTRATION INVARIANT.
        Some(manager) => {
            // Before the removal: a reader that sees the list without it sees the
            // end, and the inactive console shows its last screen (ADR-0083 D8).
            manager.save_screen_of(sess.info.id);
            // A shutdown ends the agents too, and that end is not the operator's.
            if !manager.is_stopping() {
                manager.custody.record_end(sess.info.id);
            }
            let mut map = manager
                .sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let removed = map.remove(&sess.info.id).is_some();
            tell_ended(sess);
            drop(map);
            if removed {
                notify(changes);
            }
            if let Some(audit) = &manager.audit {
                record_end(audit, &sess.info, end);
            }
        }
        // The manager is gone, so no new attachment can be registered; the
        // ones already holding this session still have to be told.
        None => tell_ended(sess),
    }
}

#[cfg(test)]
mod tests;
