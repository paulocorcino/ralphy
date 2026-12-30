//! This computer in **Update all**: it is the first one, because each host gets its version
//! (ADR-0067, amendment of 2026-12-29, V9). The daemon that starts the update ends; the next one
//! reads how it went.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Job, Phase, UpdateJobs};
use crate::own_update::{self, NotStarted};
use crate::update_record::{self, Writer};

/// How often a new daemon looks whether the update that started it ended.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct OwnUpdate {
    pub(super) phase: Phase,
    /// The version before the update.
    pub(super) from: String,
    #[serde(default)]
    pub(super) why: Option<String>,
    /// The process of the last update before this one: its record says nothing of this one.
    #[serde(default)]
    earlier: Option<Writer>,
}

impl OwnUpdate {
    pub(super) fn waiting(store: &Path) -> OwnUpdate {
        let earlier = update_record::read_in(store).unwrap_or_else(|e| {
            tracing::warn!(error = %format!("{e:#}"), "the last update is not known");
            None
        });
        OwnUpdate {
            phase: Phase::Waiting,
            from: env!("RALPHY_VERSION").to_owned(),
            why: None,
            earlier: earlier.map(|record| record.writer),
        }
    }
}

pub(super) enum OwnStep {
    Start,
    /// This daemon started in the middle of the update.
    Outcome,
}

/// What is left to do for this computer; `None` when the hosts are next.
pub(super) fn step_for(job: &mut Job) -> Option<OwnStep> {
    let own = job.this.as_mut().filter(|own| !own.phase.is_the_end())?;
    if own.phase == Phase::Waiting {
        own.phase = Phase::Changing;
        return Some(OwnStep::Start);
    }
    Some(OwnStep::Outcome)
}

impl UpdateJobs {
    /// Do `step`, and say whether this daemon goes on with the hosts.
    pub(super) fn update_this_computer(&self, step: &OwnStep) -> bool {
        let ended = match step {
            OwnStep::Start => match own_update::start(self.spawner.as_ref(), &self.store) {
                Ok(()) => {
                    (self.end_this_daemon)();
                    return false;
                }
                Err(NotStarted::Running) => Err("another update is running".to_owned()),
                Err(NotStarted::Failed(why)) => Err(why),
            },
            OwnStep::Outcome => self.how_it_went(),
        };
        let mut state = self.lock();
        if let Some(job) = state.job.as_mut() {
            job.this_computer_ended(ended);
        }
        self.changed(&state);
        true
    }

    fn how_it_went(&self) -> Result<(), String> {
        while update_record::in_progress_in(&self.store) {
            std::thread::sleep(LOOK_AGAIN);
        }
        let state = self.lock();
        let own = state.job.as_ref().and_then(|job| job.this.as_ref());
        if own.is_some_and(|own| own.from != env!("RALPHY_VERSION")) {
            return Ok(());
        }
        let earlier = own.and_then(|own| own.earlier.as_ref());
        Err(why_it_went_back(&self.store, earlier))
    }
}

fn why_it_went_back(store: &Path, earlier: Option<&Writer>) -> String {
    let record = match update_record::read_in(store) {
        Ok(record) => record.filter(|record| Some(&record.writer) != earlier),
        Err(e) => return format!("{e:#}"),
    };
    let Some(record) = record else {
        return "the update did not start".to_owned();
    };
    let why = record.result.and_then(|end| end.why);
    why.unwrap_or_else(|| {
        "the new version did not start. The old version is running again".to_owned()
    })
}

impl Job {
    /// Without the new version here, a host would get the old one: no host changes.
    fn this_computer_ended(&mut self, ended: Result<(), String>) {
        let Some(own) = self.this.as_mut() else {
            return;
        };
        let Err(why) = ended else {
            own.phase = Phase::Done;
            return;
        };
        own.phase = Phase::Failed;
        own.why = Some(why);
        for host in &mut self.hosts {
            host.phase = Phase::Cancelled;
        }
    }
}
