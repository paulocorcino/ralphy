//! `ralphy host remove --uninstall`: what ends on the host, the agreement of the operator, and
//! the uninstall itself (ADR-0067, amendment of 2026-12-30).

use std::io::Write;

use anyhow::{bail, ensure, Result};

use super::super::checks::{classify_describe, RalphyOnHost};
use super::super::consent::Consoles;
use super::super::report::Report;
use super::super::shell::{HostOp, HostOs, UninstallOp};
use super::super::ssh::{HostOutput, HostShell};
use super::keys_file::read;
use super::Session;
use crate::update::checklist::Checklist;

/// The start of the comment of a key line that Ralphy adds; the name of the computer follows.
const KEY_COMMENT: &str = "ralphy-peer@";

/// The other computers that have a key line on the host. `ours` are the keys of this one. A line
/// can stay after a computer stopped using the host.
pub(super) fn other_computers<S: HostShell>(
    s: &mut Session<'_, S>,
    ours: &[&str],
) -> Result<Vec<String>> {
    let text = read(s)?.text;
    let is_ours = |line: &str| line.split_whitespace().any(|field| ours.contains(&field));
    let mut names: Vec<String> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !is_ours(line))
        .filter_map(|line| line.split_whitespace().last()?.strip_prefix(KEY_COMMENT))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// What the uninstall ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Work {
    consoles: Consoles,
    /// `None`: the Ralphy of the host does not say.
    runs: Option<usize>,
}

/// Uninstall Ralphy from the host `name`, once the operator agreed. A host with no Ralphy is a
/// second try after the key line stayed: nothing is left to uninstall.
pub(super) fn uninstall<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    others: &[String],
    out: &mut Report<impl Write>,
) -> Result<()> {
    let ralphy = classify_describe(&s.run(&HostOp::Describe { with_token: false }, b"")?)?;
    if ralphy == RalphyOnHost::Missing {
        return out.note(&format!("{name} has no Ralphy any more."));
    }
    let work = work_on(s, &ralphy)?;
    out.agree(name, question(name, s.os, work, others))?;
    let still = format!("Ralphy was not uninstalled from {name}. {name} is still in your list");
    let done = run_uninstall(s, name, out)?;
    ensure!(done.ok(), "{still}: {}", done.stderr.trim());
    if classify_describe(&s.run(&HostOp::Version, b"")?)? != RalphyOnHost::Missing {
        bail!("{still}: its program still answers");
    }
    out.note(&format!("Uninstalled Ralphy from {name}."))
}

fn work_on<S: HostShell>(s: &mut Session<'_, S>, ralphy: &RalphyOnHost) -> Result<Work> {
    let said = s.run(&HostOp::Checklist, b"")?;
    // An older Ralphy does not know the question. A login shell may print a banner first.
    let last = said.stdout.lines().rev().find(|l| !l.trim().is_empty());
    let facts: Option<Checklist> = last.and_then(|line| serde_json::from_str(line).ok());
    Ok(Work {
        consoles: Consoles::of(ralphy),
        runs: facts.filter(|_| said.ok()).and_then(|f| f.runs),
    })
}

/// What the operator must agree to; `None` when nothing ends and nobody loses access.
fn question(name: &str, os: HostOs, work: Work, others: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    match (work.consoles, work.runs) {
        (Consoles::NotKnown, _) => parts.push(format!("All consoles on {name} will close")),
        (Consoles::None, runs) => parts.extend(will_close(0, runs)),
        (Consoles::Open(n), runs) => parts.extend(will_close(n, runs)),
    }
    if work.runs.is_none() {
        parts.push(format!("Ralphy does not know if a run works on {name} now"));
    }
    for other in others {
        parts.push(format!(
            "{other} can also use Ralphy on {name}. It will lose access"
        ));
    }
    if os == HostOs::Windows {
        parts.push(format!(
            "If {name} also has Ralphy in WSL, that one cannot open its secrets until you \
             install Ralphy on {name} again"
        ));
    }
    (!parts.is_empty()).then(|| parts.join(". "))
}

/// "3 consoles and 1 run will close".
fn will_close(consoles: usize, runs: Option<usize>) -> Option<String> {
    let counted = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {one}s")),
    };
    let counts = [
        counted(consoles, "console"),
        counted(runs.unwrap_or(0), "run"),
    ];
    let counts: Vec<String> = counts.into_iter().flatten().collect();
    (!counts.is_empty()).then(|| format!("{} will close", counts.join(" and ")))
}

/// An older Ralphy refuses the first form before it changes anything.
fn run_uninstall<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    out: &mut Report<impl Write>,
) -> Result<HostOutput> {
    let done = s.run(&HostOp::Uninstall(UninstallOp::ForRemove), b"")?;
    if done.ok() || !done.stderr.contains("unexpected argument") {
        return Ok(done);
    }
    let done = s.run(&HostOp::Uninstall(UninstallOp::Plain), b"")?;
    if done.ok() {
        for warning in done.stderr.lines().filter(|l| l.starts_with("warning:")) {
            out.note(warning)?;
        }
        out.note(&format!(
            "{name} had an older Ralphy. If you install Ralphy there again, its agents can \
             start by themselves."
        ))?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests;
