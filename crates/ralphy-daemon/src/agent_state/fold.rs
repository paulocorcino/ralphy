//! The fold engine, a copy of `ralphy-adapter-support/src/agent_state/fold.rs`
//! (ADR-0085 D7, D8): the parsed status line, the signals a vendor map gives,
//! and the fold with memory. The daemon imports no adapter crate (ADR-0059
//! §5), so the engine is here twice; each vendor's shared mapping fixture
//! holds the two copies equal.

use std::collections::BTreeSet;

use serde_json::Value;

// The same engine is in `ralphy-adapter-support/src/agent_state/fold.rs`, and
// it stays two copies: the daemon imports no adapter crate (ADR-0059 §5). Each
// vendor's shared mapping fixture holds the two copies equal.
// jscpd:ignore-start
/// One line of the status file, as `ralphy hook status` (or a vendor plugin)
/// writes it (ADR-0085 D8). A field the vendor did not send is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusLine {
    pub event: String,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_use_id: Option<String>,
    pub question: Option<String>,
    pub notification_type: Option<String>,
    pub model: Option<String>,
    /// Why a session started, such as `startup` or `clear`.
    pub source: Option<String>,
    /// The background tasks the vendor counts at a turn end (ADR-0085 E2).
    pub background: Option<u32>,
    /// How many of the background tasks are subagents.
    pub background_subagents: Option<u32>,
    /// The vendor says a background task runs, with no count.
    pub background_busy: bool,
    /// Why a turn failed: `limit` or `error` (ADR-0085 F2).
    pub failure: Option<String>,
    /// When the usage limit of a `limit` failure resets, in UTC.
    pub resets_at: Option<String>,
    pub ts: String,
}

impl StatusLine {
    /// The line parsed from its JSON text, or `None` when the text is not a
    /// JSON object.
    pub fn parse(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        v.as_object()?;
        let field = |name: &str| {
            v.get(name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let count = |name: &str| {
            v.get(name)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        Some(StatusLine {
            event: field("event").unwrap_or_default(),
            session_id: field("session_id"),
            agent_id: field("agent_id"),
            tool_name: field("tool_name"),
            tool_use_id: field("tool_use_id"),
            question: field("question"),
            notification_type: field("notification_type"),
            model: field("model"),
            source: field("source"),
            background: count("background"),
            background_subagents: count("background_subagents"),
            background_busy: v.get("background_busy").and_then(Value::as_bool) == Some(true),
            failure: field("failure"),
            resets_at: field("resets_at"),
            ts: field("ts").unwrap_or_default(),
        })
    }
}

/// The state a fold gives. `unknown` (ADR-0085 D1) is not here: it is a
/// `working` that aged past the idle window, and only a reader makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Working,
    Waiting,
    Done,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Working => "working",
            State::Waiting => "waiting",
            State::Done => "done",
        }
    }
}

/// What a `waiting` waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    /// The agent asks the operator a question.
    Question,
    /// The vendor asks the operator to allow a tool.
    Permission,
    /// An MCP server asks the operator for input.
    Elicitation,
}

/// What one status line means to the fold. A vendor's map gives one, or
/// `None` for a line that changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// A tool starts: the agent works.
    Work,
    /// The operator sent a prompt: a turn starts, and any `waiting` ends.
    TurnStart,
    /// The agent waits for the operator. `tool_use_id` is the tool use the
    /// wait is for, when the vendor names it.
    Wait {
        kind: WaitKind,
        tool_use_id: Option<String>,
        detail: String,
    },
    /// A wait may end here (a tool returned, an answer came). It ends the
    /// `waiting` only when it is for the same tool use (D7.3).
    WaitEnd { tool_use_id: Option<String> },
    /// The turn ended: the agent is idle at its prompt.
    TurnEnd,
    /// A session started: the agent is idle at its prompt, and this
    /// session is the lead from now on.
    SessionBoundary,
    /// The operator interrupted the turn (D7.4).
    Interrupt,
    /// A usage limit ended the turn (F1).
    LimitReached,
    /// Another error ended the turn (F1).
    TurnFailed,
    /// A subagent starts: the line's `agent_id` is open until its end (E4).
    SubagentStart,
    /// A subagent ends: the line's `agent_id` is no longer open (E4).
    SubagentEnd,
}

/// Why a `done` is `done`: a turn that ended is not a session that started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    TurnEnd,
    SessionBoundary,
    Interrupt,
    Limit,
    Error,
}

impl Cause {
    pub fn as_str(self) -> &'static str {
        match self {
            Cause::TurnEnd => "turn-end",
            Cause::SessionBoundary => "session-boundary",
            Cause::Interrupt => "interrupt",
            Cause::Limit => "limit",
            Cause::Error => "error",
        }
    }
}

/// One state change, folded from one status line. `ts` is the line's own
/// timestamp; `cause` is set on a `done` only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
    pub state: State,
    pub detail: Option<String>,
    pub ts: String,
    pub cause: Option<Cause>,
}

/// A vendor's map from one status line to one signal.
pub type MapFn = fn(&StatusLine) -> Option<Signal>;

/// The state the fold shows, without the time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    state: State,
    detail: Option<String>,
    cause: Option<Cause>,
    /// The background tasks a `working` after the turn end counts; `None`
    /// when there is no count.
    background: Option<u32>,
    /// How many of `background` are subagents.
    subagents: Option<u32>,
}

impl Shown {
    fn working() -> Self {
        Shown {
            state: State::Working,
            detail: None,
            cause: None,
            background: None,
            subagents: None,
        }
    }

    fn done(cause: Cause) -> Self {
        Shown {
            state: State::Done,
            detail: None,
            cause: Some(cause),
            background: None,
            subagents: None,
        }
    }

    /// A `working` after the lead's turn end, while background tasks run
    /// (D7.7).
    fn background(count: Option<u32>, subagents: Option<u32>, detail: String) -> Self {
        Shown {
            state: State::Working,
            detail: Some(detail),
            cause: None,
            background: count,
            subagents,
        }
    }
}

/// The background `working` a lead's turn end `line` gives, when the vendor
/// counts a task or says one runs (D7.7).
fn background_of(line: &StatusLine) -> Option<Shown> {
    match line.background {
        Some(n) if n > 0 => {
            let subagents = line.background_subagents.unwrap_or(0).min(n);
            let detail = tasks(subagents, n - subagents);
            Some(Shown::background(Some(n), Some(subagents), detail))
        }
        _ if line.background_busy => Some(Shown::background(None, None, "background task".into())),
        _ => None,
    }
}

/// The detail of a background count: "1 subagent", "2 shells", "1 subagent, 1 shell".
fn tasks(subagents: u32, shells: u32) -> String {
    let words = [(subagents, "subagent"), (shells, "shell")];
    let parts: Vec<String> = words
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, word)| format!("{n} {word}{}", if *n == 1 { "" } else { "s" }))
        .collect();
    parts.join(", ")
}

/// An open `waiting`: what it waits for, and the state it replaced (D7.2).
#[derive(Debug, Clone)]
struct Wait {
    kind: WaitKind,
    tool_use_id: Option<String>,
    tool_name: Option<String>,
    replaced: Option<Shown>,
}

impl Wait {
    /// Whether a wait end on `line` with `tool_use_id` ends this wait. Two
    /// known tool use ids decide (D7.3); else two known tool names; a
    /// question of an MCP server ends only at a line with no tool.
    fn ends_at(&self, line: &StatusLine, tool_use_id: Option<&String>) -> bool {
        if let (Some(mine), Some(theirs)) = (&self.tool_use_id, tool_use_id) {
            return mine == theirs;
        }
        match (&self.tool_name, &line.tool_name) {
            (Some(mine), Some(theirs)) => mine == theirs,
            (None, Some(_)) => self.kind != WaitKind::Elicitation,
            (_, None) => true,
        }
    }
}

/// The fold with memory (ADR-0085 D7): the lead session, the state shown,
/// the open `waiting`, the open subagents, and whether the lead's turn
/// ended.
#[derive(Debug, Default)]
pub struct Fold {
    lead: Option<String>,
    current: Option<Shown>,
    wait: Option<Wait>,
    subagents: BTreeSet<String>,
    turn_ended: bool,
    /// The lead worked after its turn ended: a new lead turn runs.
    lead_acted: bool,
    /// What only a console shows: the adapter's copy keeps none of it.
    said: console::Said,
}

impl Fold {
    pub fn new() -> Self {
        Fold::default()
    }

    /// What the open `waiting` waits for, or `None` when there is none.
    pub fn waiting(&self) -> Option<WaitKind> {
        self.wait.as_ref().map(|w| w.kind)
    }

    /// Fold one line. The result is the new state when the line changed the
    /// state or its detail, else `None`.
    pub fn apply(&mut self, line: &StatusLine, map: MapFn) -> Option<Observed> {
        let signal = map(line)?;
        if self.lead.is_none() && line.agent_id.is_none() {
            self.lead.clone_from(&line.session_id);
        }
        let next = self.next(line, signal)?;
        let same = self
            .current
            .as_ref()
            .is_some_and(|c| c.state == next.state && c.detail == next.detail);
        self.current = Some(next.clone());
        (!same).then(|| Observed {
            state: next.state,
            detail: next.detail,
            ts: line.ts.clone(),
            cause: next.cause,
        })
    }

    /// Whether `line` comes from the lead session (D7.1). A line with an
    /// `agent_id` is a subagent's; a line with no `session_id` is the lead's.
    fn is_lead(&self, line: &StatusLine) -> bool {
        if line.agent_id.is_some() {
            return false;
        }
        match (&self.lead, &line.session_id) {
            (Some(lead), Some(session)) => lead == session,
            _ => true,
        }
    }

    fn next(&mut self, line: &StatusLine, signal: Signal) -> Option<Shown> {
        match signal {
            // A subagent's wait is the lead's wait (D7.1).
            Signal::Wait {
                kind,
                tool_use_id,
                detail,
            } => Some(self.begin_wait(line, kind, tool_use_id, detail)),
            Signal::WaitEnd { tool_use_id } => self.end_wait(line, tool_use_id.as_ref()),
            Signal::SubagentStart => self.subagent_start(line),
            Signal::SubagentEnd => self.subagent_end(line),
            Signal::SessionBoundary if line.agent_id.is_none() => Some(self.session_boundary(line)),
            _ if !self.is_lead(line) => None,
            Signal::Work => self.work(),
            Signal::TurnStart => {
                self.turn_ended = false;
                self.lead_acted = false;
                Some(self.close(Shown::working()))
            }
            Signal::TurnEnd => Some(self.turn_end(line)),
            Signal::Interrupt => Some(self.close(Shown::done(Cause::Interrupt))),
            Signal::LimitReached => Some(self.close(Shown::done(Cause::Limit))),
            Signal::TurnFailed => Some(self.close(Shown::done(Cause::Error))),
            Signal::SessionBoundary => None,
        }
    }

    /// End any open wait and show `shown`.
    fn close(&mut self, shown: Shown) -> Shown {
        self.wait = None;
        shown
    }

    /// A lead session starts: it is the lead from now on, and no subagent of
    /// the session before stays open.
    fn session_boundary(&mut self, line: &StatusLine) -> Shown {
        self.lead.clone_from(&line.session_id);
        self.subagents.clear();
        self.lead_acted = false;
        self.close(Shown::done(Cause::SessionBoundary))
    }

    /// The lead's turn ends (D7.7): a background task the line names, else an
    /// open subagent, keeps the agent `working`; else it is `done`.
    fn turn_end(&mut self, line: &StatusLine) -> Shown {
        self.turn_ended = true;
        self.lead_acted = false;
        let shown = background_of(line)
            .or_else(|| self.open_subagents())
            .unwrap_or_else(|| Shown::done(Cause::TurnEnd));
        self.close(shown)
    }

    /// The background `working` of the open subagents, when any is open.
    fn open_subagents(&self) -> Option<Shown> {
        let n = u32::try_from(self.subagents.len()).unwrap_or(u32::MAX);
        (n > 0).then(|| Shown::background(Some(n), Some(n), tasks(n, 0)))
    }

    /// A subagent starts: it is open until its end. It changes no state.
    fn subagent_start(&mut self, line: &StatusLine) -> Option<Shown> {
        self.subagents.insert(line.agent_id.clone()?);
        None
    }

    /// A subagent ends. After the lead's turn ended, the rest still open
    /// decide, and the last one gives `done` (E4), or `working` when the lead
    /// began a new turn; before, nothing changes.
    fn subagent_end(&mut self, line: &StatusLine) -> Option<Shown> {
        let open = self.subagents.remove(line.agent_id.as_ref()?);
        if !open || !self.turn_ended {
            return None;
        }
        let shown = self
            .open_subagents()
            .unwrap_or_else(|| self.after_last_subagent());
        self.behind_wait(shown)
    }

    /// What shows when the last open subagent ends after the lead's turn end.
    fn after_last_subagent(&self) -> Shown {
        if self.lead_acted {
            Shown::working()
        } else {
            Shown::done(Cause::TurnEnd)
        }
    }

    /// Whether a background `working` is shown after the lead's turn end: a
    /// late tool line of the background task does not change it.
    fn shows_background(&self) -> bool {
        self.turn_ended
            && self
                .current
                .as_ref()
                .is_some_and(|c| c.state == State::Working && c.detail.is_some())
    }

    /// Show `shown`, or, behind an open wait, keep the `waiting` and give
    /// `shown` back when the wait ends.
    fn behind_wait(&mut self, shown: Shown) -> Option<Shown> {
        match self.wait.as_mut() {
            Some(open) => {
                open.replaced = Some(shown);
                None
            }
            None => Some(shown),
        }
    }

    fn begin_wait(
        &mut self,
        line: &StatusLine,
        kind: WaitKind,
        tool_use_id: Option<String>,
        detail: String,
    ) -> Shown {
        // A second wait keeps the state the first one replaced.
        let replaced = match self.wait.take() {
            Some(open) => open.replaced,
            None => self.current.clone(),
        };
        self.wait = Some(Wait {
            kind,
            tool_use_id,
            tool_name: line.tool_name.clone(),
            replaced,
        });
        Shown {
            state: State::Waiting,
            detail: Some(detail),
            cause: None,
            background: None,
            subagents: None,
        }
    }

    fn end_wait(&mut self, line: &StatusLine, tool_use_id: Option<&String>) -> Option<Shown> {
        match &self.wait {
            None => self.is_lead(line).then(Shown::working),
            Some(open) if open.ends_at(line, tool_use_id) => {
                let replaced = self.wait.take().and_then(|w| w.replaced);
                Some(replaced.unwrap_or_else(Shown::working))
            }
            // Another tool returned: the wait stays (D7.3).
            Some(_) => None,
        }
    }

    /// A tool starts. Behind an open wait the state stays `waiting`, and the
    /// wait now gives back `working` when it ends. A background `working`
    /// stays as it is, but marks that the lead acted; after a `done`, a new
    /// turn starts.
    fn work(&mut self) -> Option<Shown> {
        if self.wait.is_none() && self.shows_background() {
            self.lead_acted = true;
            return None;
        }
        if self.wait.is_none() {
            self.turn_ended = false;
        }
        self.behind_wait(Shown::working())
    }
}
// jscpd:ignore-end

mod console;

pub use console::APPROVED;
