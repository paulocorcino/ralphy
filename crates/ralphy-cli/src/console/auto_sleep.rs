//! `ralphy console auto-sleep`: the automatic sleep of the idle agent
//! consoles of this computer's daemon.

use std::io::Write;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

use super::Asker;

#[derive(Subcommand)]
pub(crate) enum AutoSleepCommand {
    /// Put idle agent consoles to sleep.
    ///
    /// Each console counts its idle time from now.
    On(OnArgs),
    /// Keep idle agent consoles awake.
    Off,
    /// Say if idle agent consoles go to sleep, and after what time.
    Status,
}

#[derive(Args)]
pub(crate) struct OnArgs {
    /// The idle time in minutes, from 10 minutes to 7 days (10080).
    ///
    /// Without it, the time set before stays: 60 minutes at first.
    #[arg(long, value_name = "MINUTES", value_parser = clap::value_parser!(u32).range(10..=10080))]
    after: Option<u32>,
}

pub(crate) fn run(
    cmd: &AutoSleepCommand,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<u8> {
    let console = super::console_of_this_process();
    execute(&super::ask_the_daemon, console.as_deref(), cmd, out, err)
}

/// Runs `cmd`, asked from inside `console` when there is one.
fn execute(
    ask: Asker<'_>,
    console: Option<&str>,
    cmd: &AutoSleepCommand,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<u8> {
    let change = match cmd {
        AutoSleepCommand::On(OnArgs { after: None }) => json!({ "on": true }),
        AutoSleepCommand::On(OnArgs { after: Some(time) }) => {
            json!({ "on": true, "minutes": time })
        }
        AutoSleepCommand::Off => json!({ "on": false }),
        AutoSleepCommand::Status => {
            let reply = ask("consoles.automatic-sleep.status", &json!({}))?;
            return print_setting(&reply, out);
        }
    };
    if let Some(code) = super::refuse_inside_a_console(console, err)? {
        return Ok(code);
    }
    print_setting(&ask("consoles.automatic-sleep", &change)?, out)
}

fn print_setting(reply: &Value, out: &mut impl Write) -> Result<u8> {
    let setting = reply["on"].as_bool().zip(reply["minutes"].as_u64());
    let (on, minutes) = setting.context("the daemon gave no automatic sleep setting")?;
    if on {
        writeln!(
            out,
            "an agent console goes to sleep after {minutes} idle minutes"
        )?;
    } else {
        writeln!(out, "idle agent consoles stay awake")?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use clap::Parser;

    use super::*;

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        cmd: AutoSleepCommand,
    }

    /// The exit code, the output and what the daemon was asked, for the words
    /// `args` run inside `console`.
    fn ran(args: &[&str], console: Option<&str>) -> (u8, String, Vec<(String, Value)>) {
        let words = std::iter::once("auto-sleep").chain(args.iter().copied());
        let cmd = Cli::try_parse_from(words).expect("valid words").cmd;
        let asked = RefCell::new(Vec::new());
        let ask = |verb: &str, payload: &Value| {
            asked.borrow_mut().push((verb.to_owned(), payload.clone()));
            let on = payload["on"].as_bool().unwrap_or(true);
            Ok(json!({ "status": "ok", "on": on, "minutes": 90 }))
        };
        let mut out = Vec::new();
        let code = execute(&ask, console, &cmd, &mut out, &mut Vec::new()).expect("it runs");
        let out = String::from_utf8(out).expect("text");
        (code, out, asked.into_inner())
    }

    #[test]
    fn each_word_asks_the_daemon_and_prints_the_setting_it_keeps() {
        let set = "consoles.automatic-sleep";
        let status = "consoles.automatic-sleep.status";
        let on = "an agent console goes to sleep after 90 idle minutes\n";
        let off = "idle agent consoles stay awake\n";
        let rows: [(&[&str], &str, Value, &str); 4] = [
            (&["on"], set, json!({ "on": true }), on),
            (
                &["on", "--after", "90"],
                set,
                json!({ "on": true, "minutes": 90 }),
                on,
            ),
            (&["off"], set, json!({ "on": false }), off),
            (&["status"], status, json!({}), on),
        ];
        for (args, verb, payload, text) in rows {
            let want = (0, text.to_owned(), vec![(verb.to_owned(), payload)]);
            assert_eq!(ran(args, None), want, "{args:?}");
        }
    }

    #[test]
    fn an_agent_reads_the_setting_and_does_not_change_it() {
        for args in [&["on"][..], &["off"]] {
            assert_eq!(ran(args, Some("12")), (2, String::new(), Vec::new()));
        }
        assert_eq!(ran(&["status"], Some("12")).0, 0);
    }

    #[test]
    fn the_time_has_the_limits_of_the_daemon() {
        let valid = |time: &str| Cli::try_parse_from(["auto-sleep", "on", "--after", time]).is_ok();
        assert_eq!(
            ["9", "10", "10080", "10081"].map(valid),
            [false, true, true, false]
        );
    }
}
