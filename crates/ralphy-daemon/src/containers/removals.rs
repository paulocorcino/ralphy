//! The removals that this daemon runs (ADR-0105 D16): one at a time on an engine, because
//! Podman can take another volume for one that a removal at the same time took. Each page
//! shows the one that runs, and what the last one left.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ralphy_containers::{ConfirmedItem, EngineAnswer, Halt, NamedItem, RemovalProgress};
use ralphy_containers::{RemovalReport, RemovalTarget};
use tokio::sync::watch;

use super::feed::Known;
use super::{Ending, EngineKey, TargetKind, Why};

/// By the ID of the engine.
#[derive(Debug, Clone, Default)]
pub(super) struct Removals(Arc<Mutex<HashMap<String, OfEngine>>>);

#[derive(Debug, Default)]
struct OfEngine {
    running: Option<Running>,
    last: Option<Ended>,
}

#[derive(Debug, Clone)]
struct Running {
    number: String,
    of: TargetKind,
    /// The name of a project.
    name: Option<String>,
    progress: Arc<RemovalProgress>,
    cancelled: Arc<AtomicBool>,
}

/// What a page shows of a removal that runs.
#[derive(Debug, serde::Serialize)]
struct Removing {
    number: String,
    target: TargetKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    items: Vec<NamedItem>,
    /// Those whose turn did not end yet.
    left: Vec<NamedItem>,
    cancelled: bool,
}

/// What became of the last removal of containers. That of a project or an image is the
/// reply of its verb.
#[derive(Debug, Clone, serde::Serialize)]
struct Ended {
    number: String,
    target: TargetKind,
    items: Vec<NamedItem>,
    #[serde(flatten)]
    report: RemovalReport,
}

/// An engine of the view, with its removals.
#[derive(Debug, serde::Serialize)]
pub(crate) struct EngineView {
    #[serde(flatten)]
    pub(super) answer: EngineAnswer,
    /// What a page can ask this daemon to remove several of.
    removes: &'static [TargetKind],
    #[serde(skip_serializing_if = "Option::is_none")]
    removing: Option<Removing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<Ended>,
}

impl EngineView {
    /// Only an operator removes, so only one reads what a removal does.
    pub(super) fn hide_from_machine(&mut self) {
        self.answer.engine_text = None;
        self.removing = None;
        self.removed = None;
    }
}

impl Running {
    fn shown(&self) -> Removing {
        Removing {
            number: self.number.clone(),
            target: self.of,
            name: self.name.clone(),
            items: self.progress.items(),
            left: self.progress.left(),
            cancelled: self.cancelled.load(Ordering::Relaxed),
        }
    }

    fn ended(&self, halt: Option<Halt>) -> Ended {
        Ended {
            number: self.number.clone(),
            target: self.of,
            items: self.progress.items(),
            report: self.progress.report(halt),
        }
    }
}

impl Removals {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, OfEngine>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The turn of a removal of `items`. One that runs on the engine refuses it at once.
    pub(super) fn begin(
        &self,
        engine: &EngineKey,
        (target, items): (&RemovalTarget, &[ConfirmedItem]),
        (ending, known): (Ending, watch::Sender<Known>),
    ) -> Result<Turn, Why> {
        let engine = engine.as_str().to_owned();
        let running = Running {
            number: ulid::Ulid::new().to_string(),
            of: TargetKind::of(target),
            name: match target {
                RemovalTarget::Project(name) => Some(name.clone()),
                RemovalTarget::Container(_)
                | RemovalTarget::Containers(_)
                | RemovalTarget::Image(_)
                | RemovalTarget::Volumes(_)
                | RemovalTarget::Networks(_) => None,
            },
            progress: Arc::new(RemovalProgress::of(items.to_vec())),
            cancelled: Arc::default(),
        };
        {
            let mut engines = self.lock();
            let own = engines.entry(engine.clone()).or_default();
            if own.running.is_some() {
                return Err(Why::RemovalRuns);
            }
            // A removal that leaves no result of its own hides no other one.
            if running.of.is_owned() {
                own.last = None;
            }
            own.running = Some(running.clone());
        }
        let turn = Turn {
            removals: self.clone(),
            engine,
            running,
            ending,
            known,
        };
        turn.tell();
        Ok(turn)
    }

    /// Begins no new step of the removal `number`. One that ended stays as it is.
    pub(super) fn cancel(&self, engine: &EngineKey, number: &str) {
        let engines = self.lock();
        let running = engines
            .get(engine.as_str())
            .and_then(|own| own.running.as_ref());
        if let Some(running) = running.filter(|one| one.number == number) {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// Forgets what the removal `number` left.
    pub(super) fn close(&self, engine: &EngineKey, number: &str) {
        if let Some(own) = self.lock().get_mut(engine.as_str()) {
            own.last.take_if(|last| last.number == number);
        }
    }

    pub(super) fn with(&self, answer: EngineAnswer) -> EngineView {
        let engines = self.lock();
        let own = answer.id.as_ref().and_then(|id| engines.get(id));
        EngineView {
            removes: TargetKind::OWNED,
            removing: own.and_then(|own| own.running.as_ref()).map(Running::shown),
            removed: own.and_then(|own| own.last.clone()),
            answer,
        }
    }
}

/// The turn of one removal. Its end, however it comes, lets the next one begin.
#[derive(Debug)]
pub(super) struct Turn {
    removals: Removals,
    engine: String,
    running: Running,
    ending: Ending,
    known: watch::Sender<Known>,
}

impl Turn {
    pub(super) fn engine(&self) -> &str {
        &self.engine
    }

    pub(super) fn number(&self) -> &str {
        &self.running.number
    }

    pub(super) fn ending(&self) -> &Ending {
        &self.ending
    }

    pub(super) fn progress(&self) -> &Arc<RemovalProgress> {
        &self.running.progress
    }

    pub(super) fn halt(&self) -> Option<Halt> {
        if self.ending.has_begun() {
            return Some(Halt::Ending);
        }
        let is_cancelled = self.running.cancelled.load(Ordering::Relaxed);
        is_cancelled.then_some(Halt::Cancelled)
    }

    /// The pages read the lists again.
    fn tell(&self) {
        let engine = Some(self.engine.clone());
        self.known.send_modify(|known| known.change(engine));
    }

    /// Tells the pages of the turns that ended. It has no end of its own.
    pub(super) async fn tell_each_end(&self) {
        let mut left = self.progress().left().len();
        loop {
            tokio::time::sleep(TOLD_EACH).await;
            let now = self.progress().left().len();
            if now != left {
                left = now;
                self.tell();
            }
        }
    }
}

/// An engine with no events of its own still shows how far its removal is.
const TOLD_EACH: std::time::Duration = std::time::Duration::from_millis(500);

impl Drop for Turn {
    fn drop(&mut self) {
        let is_kept = self.running.of.is_owned();
        let ended = is_kept.then(|| self.running.ended(self.halt()));
        if let Some(own) = self.removals.lock().get_mut(&self.engine) {
            own.running = None;
            own.last = ended.or(own.last.take());
        }
        self.tell();
    }
}
