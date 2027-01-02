//! The agent state a console shows: the hook lines folded at each tick,
//! the operator's input, and the silence rule over them (docs/adr/0059 §5,
//! A2).

use std::collections::VecDeque;
use std::sync::PoisonError;
use std::time::{SystemTime, UNIX_EPOCH};

use super::console_use::{leaves_unsent, scheduled_in, ConsoleUse};
use super::deactivate::AtAnEnd;
use super::SessionManager;
use crate::agent_state::conversation::{Conversation, Tracked};
use crate::agent_state::fold::Cause;
use crate::agent_state::fold::Fold;
use crate::agent_state::{AgentState, HookVendor, Observed};
use crate::process_registry::{Activity, Turn, Turns};
use crate::session::SessionId;

/// The turns a console finished, as the hooks showed them: how many, and the
/// hook time of the last one.
#[derive(Debug, Default)]
struct TurnEnds {
    count: u64,
    since: String,
}

/// A console that finished at least one turn since it started
/// (docs/adr/0085 D11). `count` only grows, so a reader that kept the last
/// count it saw knows a new turn ended when the count is higher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnEnd {
    pub id: SessionId,
    /// The window record the launch named.
    pub record: Option<String>,
    pub count: u64,
    /// The hook time of the last finished turn.
    pub since: String,
}

impl SessionManager {
    /// The consoles that finished a turn, in session order.
    pub fn turn_ends(&self) -> Vec<TurnEnd> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions
            .values()
            .filter_map(|s| {
                let status = s
                    .agent_status
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                status.turn_ends().map(|(count, since)| TurnEnd {
                    id: s.info.id,
                    record: s.info.record.clone(),
                    count,
                    since: since.to_owned(),
                })
            })
            .collect()
    }

    /// The vendor's id of the lead session of console `id`, when its hooks
    /// named one. It can resume that session, so no reply carries it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the resume of a vendor session is not built yet")
    )]
    pub(crate) fn vendor_session(&self, id: SessionId) -> Option<String> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let status = sessions
            .get(&id)?
            .agent_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (_, fold) = status.hooks.as_ref()?;
        fold.lead().map(str::to_owned)
    }
}

/// How many of `transitions` end a turn: a `done` caused by the turn end
/// (never by a session start) right after a `working`. `was` is the state
/// shown before the first one; the hook time of the last such one is
/// returned with the count.
fn turn_ends_in(was: Option<&str>, transitions: &[Observed]) -> (u64, Option<String>) {
    let mut was = was;
    let (mut count, mut since) = (0, None);
    for t in transitions {
        if t.state == "done" && t.cause == Some(Cause::TurnEnd) && was == Some("working") {
            count += 1;
            since = Some(t.since.clone());
        }
        was = Some(t.state);
    }
    (count, since)
}

/// `transitions` with `since` kept from the one before while the state word
/// stays: a new detail (a background count, a new turn) is not a new state,
/// so the time a working agent shows counts from when it began to work.
fn keep_state_start(was: Option<&Observed>, mut transitions: Vec<Observed>) -> Vec<Observed> {
    let mut before = was.map(|o| (o.state, o.since.clone()));
    for t in &mut transitions {
        if let Some((_, since)) = before.as_ref().filter(|(state, _)| *state == t.state) {
            t.since.clone_from(since);
        }
        before = Some((t.state, t.since.clone()));
    }
    transitions
}

/// Why a console's state is not reported, the reason in words, and when it
/// began.
type Unreported = (crate::agent_state::Unreported, String, SystemTime);

/// The agent state of one console, and everything the silence rule and the
/// turn count read: one value, so one lock holds it.
///
/// The one rule of its lock: read the status file's lines first, with no
/// lock held, then lock this and fold them with [`on_tick`](Self::on_tick).
/// An input folds under the same lock, so a tick and an input never store
/// over each other (ADR-0085 D7.5). This type reads no file.
pub(super) struct AgentStatus {
    id: SessionId,
    /// The vendor of the hook lines and their fold; `None` for a console
    /// without hooks.
    hooks: Option<(HookVendor, Fold)>,
    /// The last observed state, `None` until the first hook fires.
    observed: Option<Observed>,
    /// The state word and detail the list showed at the last tick. A
    /// `working` that ages into `unknown` changes what is shown with no new
    /// observation, so the change is measured against this, not against the
    /// observation.
    shown: Option<AgentState>,
    /// The time of the operator's first input with at least one byte: the
    /// start of the silence clock (docs/adr/0059 A2). Later inputs do not
    /// move it.
    first_input: Option<SystemTime>,
    /// When a tick first folded a hook line; once set, the console is never
    /// silent again.
    first_line: Option<SystemTime>,
    /// Why the state is not reported, while it lasts.
    silent: Option<Unreported>,
    /// Whether this console already logged that it became silent.
    logged_silent: bool,
    /// The turns this console finished (docs/adr/0085 D11).
    turn_ends: TurnEnds,
    /// The last turns, for the kind of each process (ADR-0088 D7).
    turns: TurnLog,
    /// The time of the operator's last input.
    last_input: Option<SystemTime>,
    /// The conversation the console can continue; `None` for a vendor whose
    /// conversation Ralphy does not continue.
    conversation: Option<Tracked>,
    /// Text was typed or pasted after the last Enter.
    unsent_text: bool,
    /// The console shows a conversation that sends no line.
    outside: bool,
}

impl AgentStatus {
    /// The state of console `id`: folded from the lines of `vendor` when it
    /// has hooks, and not reported from its start when `unreported` gives
    /// the reason and the time.
    pub(super) fn new(
        id: SessionId,
        vendor: Option<HookVendor>,
        unreported: Option<(String, SystemTime)>,
    ) -> Self {
        AgentStatus {
            id,
            hooks: vendor.map(|v| (v, Fold::new())),
            observed: None,
            shown: None,
            first_input: None,
            first_line: None,
            silent: unreported
                .map(|(reason, since)| (crate::agent_state::Unreported::NoSource, reason, since)),
            logged_silent: false,
            turn_ends: TurnEnds::default(),
            turns: TurnLog::default(),
            last_input: None,
            conversation: None,
            unsent_text: false,
            outside: false,
        }
    }

    /// This state, following the conversation the launch chose.
    pub(super) fn with_conversation(mut self, launched: Option<Conversation>) -> Self {
        let vendor = self.hooks.as_ref().map(|(vendor, _)| *vendor);
        self.conversation = Tracked::follow(vendor, launched);
        self
    }

    /// The conversation, when a line changed it since the last call.
    pub(super) fn take_conversation_moved(&mut self) -> Option<Conversation> {
        self.conversation.as_mut()?.take_moved()
    }

    /// What the end of the console's process keeps and loses. A conversation
    /// that got no prompt yet cannot continue.
    pub(super) fn at_an_end(&self) -> AtAnEnd {
        AtAnEnd {
            continues: self
                .conversation
                .as_ref()
                .is_some_and(Tracked::can_continue),
            scheduled: self.conversation.as_ref().is_some_and(Tracked::scheduled),
        }
    }

    pub(super) fn console_use(&self) -> ConsoleUse {
        ConsoleUse {
            turns: self.turns.ended,
            last_turn_end: self.turns.last_end(),
            last_input: self.last_input,
            unsent_text: self.unsent_text,
        }
    }

    /// The operator wrote to the console at `now`: the silence clock starts,
    /// and the permission `waiting` of a vendor that sends no grant event
    /// ends (ADR-0085 D7.5). The next tick reports the change.
    pub(super) fn on_input(&mut self, now: SystemTime, input: &[u8]) {
        // A key that answers a question of the agent is not text in its prompt.
        let answers = self.observed.as_ref().is_some_and(|o| o.state == "waiting");
        if let Some(unsent) = leaves_unsent(input).filter(|unsent| !(*unsent && answers)) {
            self.unsent_text = unsent;
        }
        self.first_input.get_or_insert(now);
        self.last_input = Some(now);
        if let Some(obs) = self.hooks.as_mut().and_then(|(v, f)| v.fold_input(f, now)) {
            self.observed = Some(obs);
        }
    }

    /// Whether the console shows a conversation that sends no line: its state
    /// is not reported while it does.
    pub(super) fn set_outside(&mut self, outside: bool) {
        self.outside = outside;
    }

    /// Fold the `lines` a tick read at `now`: keep the newest transition,
    /// and on ANY folded line refresh the observation's `seen` — a `working`
    /// that keeps producing `PreToolUse` lines is alive, and the staleness
    /// clock must not age it into `unknown` (§6). Then apply the silence
    /// rule; `start_failure` counts only for a vendor whose hook runs the
    /// ralphy program.
    ///
    /// Returns whether the state the list shows changed since the last tick:
    /// its word or its detail, including a `working` that ages into `unknown`
    /// (§6) with no new line, and the start or the end of a silence. A
    /// refreshed `seen` alone does not count. A console without hooks never
    /// changes.
    pub(super) fn on_tick(
        &mut self,
        lines: &[String],
        now: SystemTime,
        start_failure: Option<&str>,
    ) -> bool {
        if let Some(conversation) = &mut self.conversation {
            conversation.read(lines);
            if let Some(scheduled) = scheduled_in(lines) {
                conversation.set_scheduled(scheduled);
            }
        }
        let Some((vendor, fold)) = self.hooks.as_mut() else {
            return false;
        };
        let vendor = *vendor;
        let start_failure = start_failure.filter(|_| vendor.runs_the_ralphy_program());
        let clock = self.first_input.filter(|_| vendor.silent_by_the_clock());
        let polled = vendor.fold_lines(fold, lines, now);
        if polled.activity {
            self.first_line.get_or_insert(now);
        }
        self.count_turn_ends(&polled.transitions);
        self.turns
            .record(self.observed.as_ref(), &polled.transitions);
        let transitions = keep_state_start(self.observed.as_ref(), polled.transitions);
        if let Some(last) = transitions.into_iter().last() {
            self.observed = Some(last);
        } else if polled.activity {
            if let Some(obs) = self.observed.as_mut() {
                obs.seen = now;
            }
        }
        self.update_silence(vendor, now, clock, start_failure);
        let shown_now = self.shown_at(now);
        let changed = self.shown != shown_now;
        self.shown = shown_now;
        changed
    }

    /// The agent block the list shows at `now`: the unreported block while
    /// the state is not reported, else the observation rendered with §6
    /// staleness.
    pub(super) fn shown_at(&self, now: SystemTime) -> Option<AgentState> {
        if let Some((why, reason, since)) = self.silent.clone() {
            return Some(AgentState::unreported(why, reason, since));
        }
        let mut block = crate::agent_state::render(self.observed.as_ref()?, now);
        if let Some((_, fold)) = &self.hooks {
            block.model = fold.model().map(str::to_owned);
            block.tool = fold.tool().map(str::to_owned);
            block.stopped = fold.stopped();
            block.resets_at = fold.resets_at().map(str::to_owned);
            if block.state.as_deref() == Some("working") {
                block.background = fold.background();
                block.background_subagents = fold.background_subagents();
                block.only_background = fold.only_background_works();
            }
        }
        Some(block)
    }

    /// How many turns this console finished, and the hook time of the last
    /// one; `None` before the first.
    pub(super) fn turn_ends(&self) -> Option<(u64, &str)> {
        let ends = &self.turn_ends;
        (ends.count > 0).then_some((ends.count, ends.since.as_str()))
    }

    /// Apply the silence rule at `now` (docs/adr/0059 A2) and log one line
    /// the first time this console becomes silent. `clock` is the first input
    /// when the vendor's silence clock applies. Only a console with hooks
    /// calls this.
    fn update_silence(
        &mut self,
        vendor: HookVendor,
        now: SystemTime,
        clock: Option<SystemTime>,
        start_failure: Option<&str>,
    ) {
        let reason = crate::agent_state::silence(
            crate::agent_state::StateSource::Hooks,
            clock,
            self.first_line,
            start_failure,
            now,
        )
        .or_else(|| {
            self.outside
                .then(|| crate::agent_state::grok::OUTSIDE_REASON.to_owned())
        });
        match (reason, self.silent.is_some()) {
            (Some(reason), false) => {
                let reason = vendor.silent_reason(reason);
                if !std::mem::replace(&mut self.logged_silent, true) {
                    tracing::warn!(session = self.id, "a console became silent: {reason}");
                }
                self.silent = Some((crate::agent_state::Unreported::Silent, reason, now));
            }
            (None, true) => self.silent = None,
            (Some(_), true) | (None, false) => {}
        }
    }

    /// Add the turns `transitions` ended to this console's count.
    fn count_turn_ends(&mut self, transitions: &[Observed]) {
        let was = self.observed.as_ref().map(|o| o.state);
        let (ended, at) = turn_ends_in(was, transitions);
        if let Some(at) = at {
            self.turn_ends.count += ended;
            self.turn_ends.since = at;
        }
    }
}

impl AgentStatus {
    /// The turns and the last input the process registry reads. A console
    /// without hooks has no turn source.
    pub(super) fn activity(&self) -> Activity {
        Activity {
            turns: self.hooks.as_ref().map(|_| self.turns.turns()),
            last_input: self.last_input.map(unix_secs),
        }
    }

    /// Whether a turn started or ended since the last call.
    pub(super) fn take_turn_moved(&mut self) -> bool {
        std::mem::take(&mut self.turns.moved)
    }
}

/// How many turns a console keeps for the kind of its processes.
const TURNS_KEPT: usize = 32;

/// The last [`TURNS_KEPT`] turns of a console, from its `working` transitions.
#[derive(Debug, Default)]
struct TurnLog {
    list: VecDeque<Turn>,
    dropped: bool,
    moved: bool,
    /// How many turns ended, also the ones no longer kept.
    ended: u64,
}

impl TurnLog {
    /// Records the turns `transitions` start and end; `was` is the
    /// observation before the first one.
    fn record(&mut self, was: Option<&Observed>, transitions: &[Observed]) {
        let mut working = was.is_some_and(|o| o.state == "working");
        for t in transitions {
            let now_working = t.state == "working";
            match (working, now_working) {
                (false, true) => self.start(hook_ms(t)),
                (true, false) => self.end(hook_ms(t)),
                _ => {}
            }
            working = now_working;
        }
    }

    fn start(&mut self, at: u64) {
        if self.list.len() == TURNS_KEPT {
            self.list.pop_front();
            self.dropped = true;
        }
        self.list.push_back(Turn {
            start: at,
            end: None,
        });
        self.moved = true;
    }

    fn end(&mut self, at: u64) {
        if let Some(turn) = self.list.back_mut().filter(|t| t.end.is_none()) {
            turn.end = Some(at);
            self.moved = true;
            self.ended += 1;
        }
    }

    /// When the last turn ended; `None` while one runs.
    fn last_end(&self) -> Option<SystemTime> {
        let end = self.list.back()?.end?;
        Some(UNIX_EPOCH + std::time::Duration::from_millis(end))
    }

    fn turns(&self) -> Turns {
        Turns {
            list: self.list.iter().copied().collect(),
            dropped: self.dropped,
        }
    }
}

/// The hook time of `t` in Unix milliseconds; the time this daemon read it
/// when the hook's time does not parse.
fn hook_ms(t: &Observed) -> u64 {
    t.since
        .parse::<jiff::Timestamp>()
        .ok()
        .and_then(|ts| u64::try_from(ts.as_millisecond()).ok())
        .unwrap_or_else(|| unix_ms(t.seen))
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn unix_secs(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
