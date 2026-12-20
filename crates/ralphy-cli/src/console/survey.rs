//! `ralphy console survey`: turn the daemon's console survey on or off, and
//! sum up the lines it wrote in `<store>/console-survey/`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::{json, Value};

/// The exit code of a verb that acts, asked from inside a console.
const INSIDE_A_CONSOLE: u8 = 2;

/// The folder of the survey files, in the daemon's store; each is named for its day in UTC.
const DIR: &str = "console-survey";

#[derive(Subcommand)]
pub(crate) enum SurveyCommand {
    /// Start to record, once a minute, the processes and memory of each console.
    On,
    /// Stop to record.
    Off,
    /// Say if the survey records now.
    Status,
    /// Sum up what the survey recorded.
    Summary(SummaryArgs),
}

#[derive(Args)]
pub(crate) struct SummaryArgs {
    /// How many days back to read, today included.
    #[arg(long, default_value_t = 7)]
    days: u32,
}

/// Sends one verb to the daemon and gives its reply.
type Asker<'a> = &'a dyn Fn(&str, &Value) -> Result<Value>;

pub(crate) fn run(cmd: &SurveyCommand, out: &mut impl Write, err: &mut impl Write) -> Result<u8> {
    let console = std::env::var("RALPHY_CONSOLE_ID").ok();
    let store = ralphy_daemon::auth::store_dir()?;
    let survey = Survey {
        ask: &ask_the_daemon,
        console: console.as_deref(),
        dir: &store.join(DIR),
        today: jiff::tz::Offset::UTC
            .to_datetime(jiff::Timestamp::now())
            .date(),
    };
    survey.execute(cmd, out, err)
}

struct Survey<'a> {
    ask: Asker<'a>,
    /// `RALPHY_CONSOLE_ID`: set when the CLI runs inside a console.
    console: Option<&'a str>,
    dir: &'a Path,
    today: jiff::civil::Date,
}

impl Survey<'_> {
    fn execute(
        &self,
        cmd: &SurveyCommand,
        out: &mut impl Write,
        err: &mut impl Write,
    ) -> Result<u8> {
        let on = match cmd {
            SurveyCommand::On => true,
            SurveyCommand::Off => false,
            SurveyCommand::Status => return self.status(out),
            SurveyCommand::Summary(args) => return self.summary(args.days, out),
        };
        if self.console.is_some() {
            writeln!(
                err,
                "run this from your own terminal, not from inside a console"
            )?;
            return Ok(INSIDE_A_CONSOLE);
        }
        let reply = (self.ask)("consoles.survey", &json!({ "on": on }))?;
        print_status(&reply, out)
    }

    fn status(&self, out: &mut impl Write) -> Result<u8> {
        let reply = (self.ask)("consoles.survey.status", &json!({}))?;
        print_status(&reply, out)
    }

    fn summary(&self, days: u32, out: &mut impl Write) -> Result<u8> {
        let first = self
            .today
            .checked_sub(jiff::Span::new().days(i64::from(days.max(1)) - 1))
            .context("the first day to read")?;
        let mut text = String::new();
        for day in self.today.series(jiff::Span::new().days(-1)) {
            if day < first {
                break;
            }
            match std::fs::read_to_string(self.dir.join(format!("{day}.jsonl"))) {
                Ok(lines) => text.push_str(&lines),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e).context("reading a survey file"),
            }
        }
        Summary::of(&text).print(out)?;
        Ok(0)
    }
}

fn print_status(reply: &Value, out: &mut impl Write) -> Result<u8> {
    let on = reply["on"]
        .as_bool()
        .context("the daemon gave no survey state")?;
    let dir = reply["dir"].as_str().unwrap_or("");
    if on {
        writeln!(out, "the survey records each minute into {dir}")?;
    } else {
        writeln!(out, "the survey does not record")?;
    }
    Ok(0)
}

fn ask_the_daemon(verb: &str, payload: &Value) -> Result<Value> {
    let store = ralphy_daemon::auth::store_dir()?;
    let port = crate::daemon::daemon_port(&store);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.post(&format!("http://127.0.0.1:{port}/api/command"));
    if let Some(token) = ralphy_daemon::auth::effective_token()?.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let body = json!({ "id": 1, "verb": verb, "payload": payload });
    let mut resp = req
        .send_json(&body)
        .context("asking the daemon on this computer")?;
    if resp.status().as_u16() != 200 {
        bail!(
            "the daemon on this computer answered {}",
            resp.status().as_u16()
        );
    }
    let reply: Value = resp.body_mut().read_json().context("reading the reply")?;
    if reply.get("status").and_then(Value::as_str) != Some("ok") {
        bail!(
            "{}",
            reply
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("the daemon refused")
        );
    }
    Ok(reply)
}

/// The part of a survey line the summary reads.
#[derive(Deserialize)]
struct Line {
    at: u64,
    console: u64,
    agent: String,
    work: Option<u32>,
    memory: Option<u64>,
    commit: Option<u64>,
    idle_s: Option<u64>,
}

/// The numbers the plan of the next slice is made from.
#[derive(Debug, Default, PartialEq)]
struct Summary {
    lines: usize,
    consoles_per_agent: BTreeMap<String, usize>,
    memory: Option<(u64, u64)>,
    commit: Option<(u64, u64)>,
    /// The percent of console-minutes with a work process, of those that know.
    work_share: Option<u64>,
    /// Idle periods of at least 1, 4 and 24 hours.
    idle: [usize; 3],
}

const IDLE_HOURS: [u64; 3] = [1, 4, 24];

impl Summary {
    /// The summary of the survey lines in `text`; a line that does not parse is skipped.
    fn of(text: &str) -> Summary {
        let mut lines: Vec<Line> = text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        lines.sort_by_key(|line| (line.console, line.at));
        let mut agents: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
        for line in &lines {
            agents
                .entry(line.agent.clone())
                .or_default()
                .insert(line.console);
        }
        let work: Vec<bool> = lines.iter().filter_map(|l| l.work).map(|w| w > 0).collect();
        let with_work = work.iter().filter(|w| **w).count();
        Summary {
            lines: lines.len(),
            consoles_per_agent: agents.into_iter().map(|(a, c)| (a, c.len())).collect(),
            memory: median_and_p90(lines.iter().filter_map(|l| l.memory).collect()),
            commit: median_and_p90(lines.iter().filter_map(|l| l.commit).collect()),
            work_share: percent(with_work, work.len()),
            idle: idle_periods(&lines),
        }
    }

    fn print(&self, out: &mut impl Write) -> std::io::Result<()> {
        writeln!(out, "survey lines: {}\nconsoles per agent:", self.lines)?;
        for (agent, count) in &self.consoles_per_agent {
            writeln!(out, "  {agent}: {count}")?;
        }
        writeln!(out, "memory per console: {}", spread(self.memory))?;
        writeln!(out, "commit per console: {}", spread(self.commit))?;
        let share = self
            .work_share
            .map_or("unknown".to_owned(), |p| format!("{p}%"));
        writeln!(out, "console-minutes with a work process: {share}")?;
        let [one, four, day] = self.idle;
        writeln!(
            out,
            "idle periods: {one} of 1 hour or more, {four} of 4 hours or more, \
             {day} of 24 hours or more"
        )
    }
}

fn spread(values: Option<(u64, u64)>) -> String {
    values.map_or("unknown".to_owned(), |(median, p90)| {
        format!(
            "median {} MB, 90th percentile {} MB",
            median >> 20,
            p90 >> 20
        )
    })
}

fn percent(part: usize, whole: usize) -> Option<u64> {
    let whole = u64::try_from(whole).ok().filter(|w| *w > 0)?;
    Some(u64::try_from(part).ok()? * 100 / whole)
}

/// The median and the 90th percentile of `values`, by the nearest rank.
fn median_and_p90(mut values: Vec<u64>) -> Option<(u64, u64)> {
    values.sort_unstable();
    let rank = |p: usize| {
        values
            .get((values.len() * p).div_ceil(100).max(1) - 1)
            .copied()
    };
    Some((rank(50)?, rank(90)?))
}

/// Counts the idle periods of each console, sorted by console and time. A
/// period ends where `idle_s` goes down, or where the lines of its console end.
fn idle_periods(lines: &[Line]) -> [usize; 3] {
    let mut counts = [0; 3];
    for (i, line) in lines.iter().enumerate() {
        let Some(idle) = line.idle_s else { continue };
        let next = lines.get(i + 1).filter(|n| n.console == line.console);
        if next.and_then(|n| n.idle_s).is_some_and(|n| n >= idle) {
            continue;
        }
        for (count, hours) in counts.iter_mut().zip(IDLE_HOURS) {
            *count += usize::from(idle >= hours * 3600);
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn survey<'a>(ask: Asker<'a>, console: Option<&'a str>, dir: &'a Path) -> Survey<'a> {
        Survey {
            ask,
            console,
            dir,
            today: "2026-12-18".parse().expect("a date"),
        }
    }

    #[test]
    fn the_survey_verbs_are_refused_inside_a_console() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let asked = std::cell::Cell::new(0);
        let ask = |_: &str, _: &Value| {
            asked.set(asked.get() + 1);
            Ok(json!({ "status": "ok", "on": true, "dir": "" }))
        };
        for cmd in [SurveyCommand::On, SurveyCommand::Off] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = survey(&ask, Some("12"), dir.path())
                .execute(&cmd, &mut out, &mut err)
                .expect("it runs");
            assert_eq!(code, 2);
            assert_eq!(out, Vec::<u8>::new());
            let text = String::from_utf8(err).expect("text");
            assert!(text.contains("not from inside a console"), "{text}");
        }
        assert_eq!(asked.get(), 0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = survey(&ask, None, dir.path())
            .execute(&SurveyCommand::On, &mut out, &mut err)
            .expect("it runs");
        assert_eq!((code, asked.get()), (0, 1));
    }

    #[test]
    fn the_survey_summary_of_a_fixture() {
        let mb = 1 << 20;
        let line = |at: u64, console: u64, agent: &str, work: u32, memory: u64| {
            json!({ "at": at, "console": console, "agent": agent, "kind": "agent",
                "mode": "job", "count": 2, "work": work, "memory": memory * mb,
                "commit": null, "cpu_ms": null, "io_bytes": null, "state": null,
                "idle_s": 0 })
            .to_string()
        };
        let text = [
            line(60, 1, "claude", 0, 100),
            line(120, 1, "claude", 1, 300),
            line(60, 2, "codex", 0, 200),
            line(120, 2, "codex", 0, 400),
            line(60, 3, "claude", 0, 500),
        ]
        .join("\n");
        let summary = Summary::of(&text);
        assert_eq!(summary.memory, Some((300 * mb, 500 * mb)));
        assert_eq!(summary.work_share, Some(20));
        assert_eq!(summary.commit, None);
        let agents: Vec<(&str, usize)> = summary
            .consoles_per_agent
            .iter()
            .map(|(a, c)| (a.as_str(), *c))
            .collect();
        assert_eq!(agents, [("claude", 2), ("codex", 1)]);
    }
}
