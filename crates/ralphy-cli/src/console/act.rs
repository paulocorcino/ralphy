//! `ralphy console deactivate`, `continue` and `new`: end the processes of a
//! console and keep its conversation, or start the console again (ADR-0083
//! amendment 2026-12-20, D20).

use std::io::{IsTerminal, Write};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Args;
use ralphy_daemon::desk::{DeskRecord, DeskStore};
use ralphy_daemon::session::{AskFirst, Deactivation, MainAction};
use serde::Deserialize;
use serde_json::Value;

use super::UNKNOWN_CONSOLE;

/// How long the daemon has to act: a start waits in the start queue.
const ACT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Args)]
pub(crate) struct ActArgs {
    /// The id or the name of the console.
    console: String,
    /// Do not ask first.
    #[arg(long)]
    yes: bool,
}

#[derive(Args)]
pub(crate) struct ContinueArgs {
    /// The id or the name of the console.
    console: String,
}

/// One verb and the console it is for.
#[derive(Clone, Copy)]
pub(super) enum Act<'a> {
    Deactivate(&'a ActArgs),
    Continue(&'a ContinueArgs),
    New(&'a ActArgs),
}

impl Act<'_> {
    fn key(&self) -> &str {
        match self {
            Act::Deactivate(args) | Act::New(args) => &args.console,
            Act::Continue(args) => &args.console,
        }
    }
}

/// The answer of the daemon to an action: its HTTP status and its body.
type Answer = (u16, String);

/// What the verbs read, ask and send.
struct Desk<'a> {
    read: super::Reader<'a>,
    post: &'a dyn Fn(&str) -> Result<Answer>,
    /// Asks the operator to go on, after the line that says what is lost.
    agrees: &'a dyn Fn(&str) -> Result<bool>,
    /// The id of this computer's daemon.
    me: Option<String>,
}

pub(super) fn run(act: Act<'_>, out: &mut impl Write, err: &mut impl Write) -> Result<u8> {
    if let Some(code) =
        super::refuse_inside_a_console(super::console_of_this_process().as_deref(), err)?
    {
        return Ok(code);
    }
    let desk = Desk {
        read: &super::read_from_daemon,
        post: &post_to_daemon,
        agrees: &ask_the_operator,
        me: ralphy_daemon::identity::load_current()?.map(|i| i.id.to_string()),
    };
    desk.execute(act, out, err)
}

fn post_to_daemon(path: &str) -> Result<Answer> {
    let store = ralphy_daemon::auth::store_dir()?;
    let port = crate::daemon::daemon_port(&store);
    crate::doctor::post_to_daemon(port, path, ACT_TIMEOUT)
}

fn ask_the_operator(lost: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("{lost} Nobody can answer here: run again with --yes to go on");
    }
    outln!("{lost}");
    let answer = crate::init::ask_yes_no("Go on?", false)?;
    Ok(crate::daemon::confirm::agrees(&answer))
}

/// A live session, as much as the verbs need of it.
#[derive(Debug, Clone, Deserialize)]
struct Live {
    id: u64,
    #[serde(default)]
    record: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    deactivation: Option<Deactivation>,
}

/// The body of `GET /api/sessions/action`.
#[derive(Deserialize)]
struct ActionReply {
    action: MainAction,
}

/// A console of the desk, and the session that serves it when it is active.
#[derive(Debug, Clone)]
struct Found {
    window: DeskRecord,
    live: Option<Live>,
}

impl Found {
    fn name(&self) -> &str {
        let live = self.live.as_ref().and_then(|l| l.name.as_deref());
        let name = self.window.console_name.as_deref().or(live);
        name.unwrap_or(&self.window.id)
    }

    /// Whether `key` names this console: its name in the workbench, or the
    /// name of its session.
    fn is_named(&self, key: &str) -> bool {
        let live = self.live.as_ref().and_then(|l| l.name.as_deref());
        self.window.console_name.as_deref() == Some(key) || live == Some(key)
    }

    fn has_id(&self, key: &str) -> bool {
        self.window.id == key || self.live.as_ref().is_some_and(|l| l.id.to_string() == key)
    }
}

/// The consoles of the desk `windows`, each with its session in `live`.
fn consoles(windows: Vec<DeskRecord>, live: &[Live]) -> Vec<Found> {
    windows
        .into_iter()
        .map(|window| Found {
            live: live
                .iter()
                .find(|l| l.record.as_deref() == Some(&window.id))
                .cloned(),
            window,
        })
        .collect()
}

/// The consoles `key` names: the one with that id, else each with that name.
fn matches(all: Vec<Found>, key: &str) -> Vec<Found> {
    if let Some(found) = all.iter().find(|f| f.has_id(key)) {
        return vec![found.clone()];
    }
    all.into_iter().filter(|f| f.is_named(key)).collect()
}

impl Desk<'_> {
    fn execute(&self, act: Act<'_>, out: &mut impl Write, err: &mut impl Write) -> Result<u8> {
        let found = match matches(self.consoles()?, act.key()).as_slice() {
            [] => {
                writeln!(err, "no console {:?} in the workbench", act.key())?;
                return Ok(UNKNOWN_CONSOLE);
            }
            [one] => one.clone(),
            many => {
                let ids: Vec<&str> = many.iter().map(|f| f.window.id.as_str()).collect();
                let ids = ids.join(", ");
                let key = act.key();
                writeln!(
                    err,
                    "more than one console is named {key:?}, use an id: {ids}"
                )?;
                return Ok(UNKNOWN_CONSOLE);
            }
        };
        let owner = found.window.daemon_id.as_deref();
        if owner.is_some_and(|id| Some(id) != self.me.as_deref()) {
            bail!("this console belongs to another daemon: run the command on its computer");
        }
        match act {
            Act::Deactivate(args) => self.deactivate(&found, args.yes, out),
            Act::Continue(_) => self.continue_console(&found, out),
            Act::New(args) => self.start_new(&found, args.yes, out),
        }
    }

    fn consoles(&self) -> Result<Vec<Found>> {
        let desk: DeskStore = serde_json::from_value((self.read)("/api/desk")?)
            .context("reading the daemon's desk")?;
        let live: Vec<Live> = serde_json::from_value((self.read)("/api/sessions?local=1")?)
            .context("reading the daemon's consoles")?;
        Ok(consoles(desk.windows, &live))
    }

    fn deactivate(&self, found: &Found, yes: bool, out: &mut impl Write) -> Result<u8> {
        let name = found.name();
        let Some(live) = &found.live else {
            writeln!(out, "{name} is already inactive")?;
            return Ok(0);
        };
        let lost = losses(live.deactivation.as_ref());
        // The daemon refuses an Always on console: there is nothing to ask.
        let asks = !lost.is_empty() && !yes && !found.window.always_on;
        if asks && !(self.agrees)(&lost)? {
            return nothing_changed(out);
        }
        let body = self.act(&format!("/api/sessions/deactivate?id={}", live.id))?;
        match body.get("processes_left").and_then(Value::as_u64) {
            Some(left) => writeln!(out, "deactivated {name}; {left} of its processes still run")?,
            None => writeln!(out, "deactivated {name}")?,
        }
        Ok(0)
    }

    fn continue_console(&self, found: &Found, out: &mut impl Write) -> Result<u8> {
        let name = found.name();
        if found.live.is_some() {
            writeln!(out, "{name} already runs")?;
            return Ok(0);
        }
        self.start(found, "continue")?;
        writeln!(out, "continued {name}")?;
        Ok(0)
    }

    fn start_new(&self, found: &Found, yes: bool, out: &mut impl Write) -> Result<u8> {
        if !yes {
            if let Some(lost) = self.left_behind(found)? {
                if !(self.agrees)(lost)? {
                    return nothing_changed(out);
                }
            }
        }
        self.start(found, "start_new")?;
        writeln!(out, "started {} new", found.name())?;
        Ok(0)
    }

    /// What a new start ends or leaves, or `None` when there is nothing.
    fn left_behind(&self, found: &Found) -> Result<Option<&'static str>> {
        if found.live.is_some() {
            return Ok(Some("This ends what runs in the console now."));
        }
        let path = format!("/api/sessions/action?record={}", found.window.id);
        let reply: ActionReply =
            serde_json::from_value((self.read)(&path)?).context("reading the console's action")?;
        Ok(match reply.action {
            MainAction::Continue => Some("The last conversation of the console is left."),
            MainAction::StartNew => None,
        })
    }

    fn start(&self, found: &Found, action: &str) -> Result<()> {
        let record = &found.window.id;
        self.act(&format!(
            "/api/sessions/start?record={record}&action={action}"
        ))?;
        Ok(())
    }

    /// Send one action; a refusal is an error with the daemon's words.
    fn act(&self, path: &str) -> Result<Value> {
        let (status, body) = (self.post)(path)?;
        match status {
            200 => serde_json::from_str(&body).context("reading the reply of the daemon"),
            404 => bail!("the console is no longer on the daemon"),
            _ if body.is_empty() => bail!("the daemon answered {status}"),
            _ => bail!("{body}"),
        }
    }
}

fn nothing_changed(out: &mut impl Write) -> Result<u8> {
    writeln!(out, "nothing changed")?;
    Ok(0)
}

/// What a deactivation may lose; empty when there is nothing to ask.
fn losses(offer: Option<&Deactivation>) -> String {
    let Some(Deactivation::Ready { ask }) = offer else {
        return String::new();
    };
    if ask.is_empty() {
        return String::new();
    }
    let mut lost: Vec<&str> = ask.iter().copied().map(loss).collect();
    lost.push("Text you did not send is lost.");
    lost.join(" ")
}

fn loss(reason: AskFirst) -> &'static str {
    match reason {
        AskFirst::ConversationEnds => "This conversation cannot continue: it ends.",
        AskFirst::Working => "The agent is working. Its current turn stops.",
        AskFirst::Waiting => "The agent waits for your answer.",
        AskFirst::WorkProcesses => "Its work processes end.",
        AskFirst::ScheduledTasks => "Its scheduled tasks do not run while it is inactive.",
        AskFirst::UnknownState => "The state of the agent is not known.",
    }
}

#[cfg(test)]
mod tests;
