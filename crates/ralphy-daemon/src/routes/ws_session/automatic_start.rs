//! The automatic start (ADR-0083 amendment 2026-12-28, D13): after a daemon
//! start, the daemon starts by itself each Always on console and each console
//! that was active when it stopped, through the start queue, with no page open. The
//! consoles that a page of another daemon opened here come after its own
//! (amendment 2026-12-30).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::refuse::Refusal;
use super::upgrade::{Open, Opened};
use super::{RecordAt, SessionHost, SessionQuery};
use crate::audit::Audit;
use crate::desk::{self, DeskRecord, DeskStore};
use crate::routes::audit_layer::SocketAudit;
use crate::routes::{blocking_read, RouterShared};
use crate::wording::failure_message;
use crate::{automatic_start, session};

/// How long the daemon runs after its last automatic start until its own start
/// went well. Tuned by use.
const SETTLES_AFTER: Duration = Duration::from_mins(5);

/// The agent consoles of this daemon (`me`) that it starts by itself and no
/// session of `live` serves: the Always on ones, then the ones that `active`
/// says yes to, each in the order of the desk. A record with no daemon id is
/// this daemon's. A free console never starts by itself: an Always on mark
/// that an older build wrote on one starts nothing.
fn waiting_records<'a>(
    desk: &'a DeskStore,
    me: Option<&str>,
    live: &[session::SessionInfo],
    active: impl Fn(&str) -> bool,
) -> Vec<&'a DeskRecord> {
    let waits = |r: &&DeskRecord| r.kind == "agent" && is_local(r, me) && !is_served(r, live);
    let (always_on, others): (Vec<_>, Vec<_>) =
        desk.windows.iter().filter(waits).partition(|r| r.always_on);
    let active = others.into_iter().filter(|r| active(&r.id));
    always_on.into_iter().chain(active).collect()
}

fn is_served(record: &DeskRecord, live: &[session::SessionInfo]) -> bool {
    live.iter().any(|s| s.record.as_deref() == Some(&record.id))
}

/// This daemon's own desk has `record`, so it decides on its start.
fn has(desk: &DeskStore, record: &str) -> bool {
    desk.windows.iter().any(|w| w.id == record)
}

pub(super) fn is_local(record: &DeskRecord, me: Option<&str>) -> bool {
    record.daemon_id.as_deref().is_none_or(|id| Some(id) == me)
}

/// A console that waits for its start.
struct Waiting {
    record: DeskRecord,
    /// The daemon whose desk has the record, when it is not this one.
    elsewhere: Option<String>,
}

/// The launch a desk record asks for: the same request the page relaunches it
/// with. A repo of `~` is the home folder, so no repo.
pub(super) fn query_for(record: &DeskRecord) -> SessionQuery {
    let repo = Some(record.repo.clone()).filter(|r| !r.is_empty() && r != "~");
    let base = SessionQuery {
        repo,
        record: Some(record.id.clone()),
        ..SessionQuery::default()
    };
    if record.kind == "agent" {
        return SessionQuery {
            agent: Some(record.agent.clone()),
            checkout: record.checkout.clone(),
            name: record.console_name.clone(),
            ..base
        };
    }
    let command = Some(record.agent.clone()).filter(|a| !a.is_empty() && a != "console");
    SessionQuery {
        console: Some(1),
        command,
        ..base
    }
}

/// What the automatic start reads: the desk file and the sessions it starts in.
struct StartPass {
    desk_path: PathBuf,
    host: SessionHost,
    audit: Arc<Audit>,
}

impl StartPass {
    /// Start the waiting consoles one after the other, then wait until the
    /// daemon's own start went well. A stop of the daemon ends it, and the
    /// consoles that are left keep their mark for the next daemon.
    async fn run<F>(&self, start: impl Fn(SessionQuery) -> F, settles_after: Duration)
    where
        F: Future<Output = Result<(), String>>,
    {
        let all = async {
            self.start_waiting(start).await;
            tokio::time::sleep(settles_after).await;
            self.host.sessions.settle_start();
        };
        let mut shutdown = self.host.shutdown.clone();
        let stopped = async {
            if shutdown.wait_for(|stop| *stop).await.is_err() {
                // The sender is gone, so nobody can ask for a stop.
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            biased;
            () = stopped => {}
            () = all => {}
        }
    }

    async fn start_waiting<F>(&self, start: impl Fn(SessionQuery) -> F)
    where
        F: Future<Output = Result<(), String>>,
    {
        let sessions = &self.host.sessions;
        if !self.starts_active_consoles().await {
            sessions.drop_start_marks();
        }
        if sessions.starts_are_blocked() {
            tracing::warn!(
                "no console starts by itself: the daemon ended early after each of its last \
                 two starts. Start the consoles by hand; the next start of the daemon after \
                 one that runs some minutes starts them again"
            );
            return;
        }
        for picked in self.waiting().await {
            // The consoles before this one took time to start: look again.
            let now = self.waiting().await;
            let Some(next) = now.iter().find(|w| w.record.id == picked.record.id) else {
                continue;
            };
            let record = &next.record.id;
            match start(self.query(next)).await {
                Ok(()) if next.elsewhere.is_some() => sessions.wait_for_its_desk(record),
                Ok(()) => {}
                Err(reason) => {
                    sessions.drop_start_mark(record);
                    tracing::warn!(%record, %reason, "a console did not start by itself");
                }
            }
        }
    }

    async fn starts_active_consoles(&self) -> bool {
        let desk = self.desk_path.clone();
        let on = blocking_read(move || desk.parent().is_none_or(automatic_start::is_on));
        on.await.unwrap_or(true)
    }

    /// The consoles that wait for their start now.
    async fn waiting(&self) -> Vec<Waiting> {
        let path = self.desk_path.clone();
        let mut desk = match blocking_read(move || desk::load_from(&path)).await {
            Some(Ok(desk)) => desk,
            Some(Err(error)) => {
                tracing::warn!(error = %format!("{error:#}"), "automatic start: desk unreadable");
                // The consoles of other desks are not in that file.
                DeskStore::default()
            }
            None => DeskStore::default(),
        };
        let sessions = &self.host.sessions;
        for own in &mut desk.windows {
            own.always_on |= sessions.is_always_on_elsewhere(&own.id);
        }
        let me = self.host.identity.current().map(|i| i.id.to_string());
        let marked = sessions.records_to_start();
        let active = |id: &str| marked.contains(id);
        let live = sessions.list();
        let own = waiting_records(&desk, me.as_deref(), &live, active);
        let mut waiting: Vec<_> = own
            .into_iter()
            .map(|record| Waiting {
                record: record.clone(),
                elsewhere: None,
            })
            .collect();
        let others = sessions.to_start_for_other_desks().into_iter();
        let others = others.filter(|r| !is_served(&r.record, &live) && !has(&desk, &r.record.id));
        waiting.extend(others.map(|other| Waiting {
            record: other.record,
            elsewhere: Some(other.desk),
        }));
        waiting
    }

    /// Only an Always on console starts a new conversation by itself.
    fn query(&self, Waiting { record, elsewhere }: &Waiting) -> SessionQuery {
        let at = match elsewhere {
            Some(_) => RecordAt::OtherDesk,
            None => RecordAt::OwnDesk(self.desk_path.clone()),
        };
        SessionQuery {
            automatic: Some(at),
            // The entry can go while the launch is built: the new one names it.
            desk: elsewhere.clone(),
            continue_only: !record.always_on,
            ..query_for(record)
        }
    }

    /// Launch one console, or say why it did not start. The attachment is
    /// dropped: no page holds the session.
    async fn start(&self, query: SessionQuery) -> Result<(), String> {
        let who = SocketAudit::of(Arc::clone(&self.audit), None);
        match Open::new(query, self.host.clone(), who).decide().await {
            Opened::Session { .. } => Ok(()),
            Opened::Refused(Refusal::Refuse { message, .. }) => Err(message),
            Opened::Refused(Refusal::Fail(failure, _)) => Err(failure_message(&failure)),
            Opened::Refused(Refusal::Supersede { .. }) => Err("superseded".to_owned()),
            Opened::Relay(_) => Err("the console lives on another daemon".to_owned()),
        }
    }
}

/// Run the automatic start once, in the background, for the router of `shared`.
/// A router with no store folder has no desk of its own, and starts nothing.
pub(crate) fn spawn_automatic_start(shared: &RouterShared) {
    if !has_store(&shared.desk_path) {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let pass = StartPass {
        desk_path: shared.desk_path.clone(),
        host: SessionHost::of(shared),
        audit: Arc::clone(&shared.audit),
    };
    runtime.spawn(async move { pass.run(|query| pass.start(query), SETTLES_AFTER).await });
}

fn has_store(desk_path: &Path) -> bool {
    desk_path
        .parent()
        .is_some_and(|dir| !dir.as_os_str().is_empty())
}

#[cfg(test)]
mod tests;
