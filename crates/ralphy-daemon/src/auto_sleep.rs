//! The idle-time trigger (ADR-0083 D10, amendment 2026-12-23 (2)): while the
//! operator turns it on, a console with no use for the whole idle time, and
//! that nothing holds, is deactivated.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

mod at_once;
mod rule;
mod setting;

pub(crate) use at_once::{deactivate_all, idle_now, IdleConsole, IdleNow, Listed};
pub use rule::IdleBlocker;
use rule::{blocker, Clock, Facts, Use};
pub(crate) use setting::Setting;

use crate::process_registry::{Metrics, Observer, ObserverGuard};
use crate::session::{IdleEnd, SessionId, SessionInfo, SessionManager};

/// How often a pass looks at the consoles.
pub(crate) const EVERY: Duration = Duration::from_secs(30);
/// The most time one pass adds to a clock: a longer gap is a computer that slept.
const MOST_PER_PASS: Duration = Duration::from_secs(60);
/// A move of the shown time below this tells no page.
const SAME_TIME_SECS: u64 = 60;

/// What the trigger does with a console: when it deactivates it, in Unix
/// seconds, or what holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomaticSleep {
    At(u64),
    Held(IdleBlocker),
}

impl AutomaticSleep {
    /// Whether a page that shows `other` shows this one too.
    fn reads_as(self, other: Self) -> bool {
        match (self, other) {
            (Self::At(a), Self::At(b)) => a.abs_diff(b) < SAME_TIME_SECS,
            _ => self == other,
        }
    }
}

/// What a pass reads outside the session list.
pub(crate) struct Look {
    pub(crate) always_on: BTreeSet<String>,
    /// The consoles with an open attention request.
    pub(crate) open_requests: HashSet<SessionId>,
}

/// The trigger of one daemon.
#[derive(Default)]
pub(crate) struct AutoSleep {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    setting: Setting,
    /// Keeps the processes of the consoles read, while the trigger is on.
    #[expect(dead_code, reason = "held for its drop: it ends the sampling")]
    observer: Option<ObserverGuard>,
    clocks: HashMap<SessionId, Clock>,
    plans: HashMap<SessionId, AutomaticSleep>,
}

impl AutoSleep {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn setting(&self) -> Setting {
        self.lock().setting
    }

    pub(crate) fn plan(&self, id: SessionId) -> Option<AutomaticSleep> {
        self.lock().plans.get(&id).copied()
    }

    /// Follow `setting`; every console starts its idle time again.
    pub(crate) fn follow(&self, setting: Setting, sessions: &SessionManager) {
        let observer = setting.on.then(|| {
            sessions.registry().observe(Observer {
                every: EVERY,
                metrics: Metrics {
                    totals: true,
                    per_process: false,
                },
            })
        });
        *self.lock() = State {
            setting,
            observer,
            ..State::default()
        };
        sessions.tell_changed();
    }

    /// Add `passed` to each clock, and keep what the pass decides of each
    /// console. Returns the consoles whose idle time ended, and whether a
    /// page must read the list again.
    fn advance(&self, seen: &[Seen], passed: Duration) -> (Vec<SessionId>, bool) {
        let mut state = self.lock();
        let limit = state.setting.idle_time();
        let mut clocks = HashMap::new();
        let mut plans = HashMap::new();
        let mut due = Vec::new();
        for console in seen {
            let before = state.clocks.get(&console.id).copied();
            let clock = Clock::after(before, console.used, passed.min(MOST_PER_PASS));
            clocks.insert(console.id, clock);
            let left = limit.saturating_sub(clock.idle).as_secs();
            let plan = console
                .held
                .map_or(AutomaticSleep::At(now() + left), AutomaticSleep::Held);
            plans.insert(console.id, plan);
            if console.held.is_none() && clock.idle >= limit {
                due.push(console.id);
            }
        }
        let same = plans.len() == state.plans.len()
            && plans.iter().all(|(id, plan)| {
                let shown = state.plans.get(id);
                shown.is_some_and(|shown| plan.reads_as(*shown))
            });
        state.clocks = clocks;
        if !same {
            state.plans = plans;
        }
        (due, !same)
    }

    /// With nothing known of the consoles, the pages show no plan.
    fn forget_plans(&self, sessions: &SessionManager) {
        let plans = std::mem::take(&mut self.lock().plans);
        if !plans.is_empty() {
            sessions.tell_changed();
        }
    }

    /// The setting, when the console `id` had no use but `used` for its whole
    /// idle time.
    fn due(&self, id: SessionId, used: Use) -> Option<Setting> {
        let state = self.lock();
        let clock = state.clocks.get(&id)?;
        let due = state.setting.on && clock.stands_at(used, state.setting.idle_time());
        due.then_some(state.setting)
    }

    /// Start the clock of console `id` again: its deactivation failed.
    fn start_again(&self, id: SessionId) {
        self.lock().clocks.remove(&id);
    }
}

/// What a pass saw of one console.
struct Seen {
    id: SessionId,
    used: Use,
    held: Option<IdleBlocker>,
}

/// `None` for a console that offers no Deactivate.
fn seen(sessions: &SessionManager, info: &SessionInfo, look: &Look) -> Option<Seen> {
    let offer = info.deactivation.as_ref()?;
    let record = info.record.as_deref()?;
    let usage = sessions.console_use(info.id)?;
    let used = Use {
        turns: usage.turns,
        last_input: usage.last_input,
        open_request: look.open_requests.contains(&info.id),
        always_on: look.always_on.contains(record) || sessions.is_always_on_elsewhere(record),
    };
    let held = blocker(Facts {
        offer,
        used,
        processes_read: info.processes.as_ref().is_none_or(|p| p.work.is_some()),
        unsent_text: usage.unsent_text,
    });
    Some(Seen {
        id: info.id,
        used,
        held,
    })
}

/// One pass, `passed` after the one before. `look` reads the desk and the
/// attention list; with none, the pass does nothing.
pub(crate) async fn pass<F>(sessions: &Arc<SessionManager>, passed: Duration, look: impl Fn() -> F)
where
    F: Future<Output = Option<Look>>,
{
    let trigger = sessions.auto_sleep();
    if !trigger.setting().on {
        return;
    }
    let Some(now) = look().await else {
        trigger.forget_plans(sessions);
        return;
    };
    let consoles: Vec<Seen> = sessions
        .list()
        .iter()
        .filter_map(|info| seen(sessions, info, &now))
        .collect();
    let (due, changed) = trigger.advance(&consoles, passed);
    if changed {
        sessions.tell_changed();
    }
    for id in due {
        // The consoles before this one took time to end: look again.
        let Some(now) = look().await else {
            return;
        };
        put_to_sleep(sessions, id, &now).await;
    }
}

async fn put_to_sleep(sessions: &Arc<SessionManager>, id: SessionId, look: &Look) {
    let trigger = sessions.auto_sleep();
    // Read before the facts, so a use after them ends the attempt.
    let Some(used) = sessions.console_use(id) else {
        return;
    };
    let info = sessions.get(id);
    let console = info.and_then(|info| seen(sessions, &info, look));
    let free = console.filter(|c| c.held.is_none());
    let Some(setting) = free.and_then(|c| trigger.due(id, c.used)) else {
        return;
    };
    let minutes = setting.minutes();
    let always_on = |record: &str| look.always_on.contains(record);
    let end = IdleEnd {
        used,
        minutes: Some(minutes),
    };
    match sessions.deactivate_idle(id, always_on, end).await {
        Ok(_) => tracing::info!(session = id, minutes, "deactivated an idle console"),
        Err(why) => {
            tracing::warn!(session = id, ?why, "an idle console was not deactivated");
            trigger.start_again(id);
        }
    }
}

/// Run a pass each [`EVERY`] until the daemon stops.
pub(crate) async fn run<F>(
    sessions: Arc<SessionManager>,
    look: impl Fn() -> F,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) where
    F: Future<Output = Option<Look>>,
{
    let mut tick = tokio::time::interval(EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = Instant::now();
    loop {
        tokio::select! {
            _ = shutdown.changed() => return,
            _ = tick.tick() => {
                let passed = last.elapsed();
                last = Instant::now();
                pass(&sessions, passed, &look).await;
            }
        }
    }
}

/// Follow the setting of the store `store`, at the daemon's start.
pub(crate) fn resume(sessions: &SessionManager, store: &Path) {
    let setting = Setting::load(store);
    if setting.on {
        sessions.auto_sleep().follow(setting, sessions);
    } else {
        sessions.auto_sleep().lock().setting = setting;
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(crate) mod tests;
