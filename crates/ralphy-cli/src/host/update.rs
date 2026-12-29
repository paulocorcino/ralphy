//! `ralphy host update`: bring a paired host to the version of this computer (ADR-0067,
//! amendment of 2026-12-29, V4–V7).

use std::io::Write;

use anyhow::{anyhow, bail, Result};
use ralphy_daemon::peer::key::NewKey;
use ralphy_daemon::peer::PeerDescriptor;
use ralphy_release::{order, Build, Order};

use super::checks::{classify_describe, parse_facts, RalphyOnHost};
use super::consent::Consoles;
use super::install::{offer, Fetch, Offer};
use super::pair::{saved_host, sign_in, Destination, Local, Session};
use super::report::Report;
use super::send;
use super::shell::{HostOp, InstalledOp};
use super::ssh::HostShell;
use super::update_rule::{findings, more_than, version_finding, Action, Finding, Question};
use crate::update::checklist::Checklist;

/// The parts of an update that a test replaces.
pub(crate) struct Outside<'a> {
    /// The version that the daemon of a paired host answers through the tunnel.
    pub(crate) version_through_tunnel: &'a dyn Fn(&PeerDescriptor) -> Result<String, String>,
    pub(crate) wait: &'a dyn Fn(),
}

/// Which part of the update this command does. The update job of the daemon asks its question
/// in the page, between two commands.
pub(crate) enum Step {
    /// All of it, with the question at the terminal.
    Whole,
    /// Up to the question. The part file stays on the host.
    Prepare,
    /// The rest, after the operator agreed to these facts.
    Finish(Box<Checklist>),
    /// The operator said no.
    Discard,
    /// Only read how the change ended: the command that made it is gone.
    Outcome,
}

pub(crate) fn update(
    shell: &mut impl HostShell,
    local: &Local<'_>,
    (destination, step): (
        Destination<'_, impl FnOnce(&NewKey<'_>) -> Result<()>>,
        &Step,
    ),
    (fetch, outside): (&mut impl Fetch, &Outside<'_>),
    out: &mut Report<impl Write>,
) -> Result<()> {
    let mut s = sign_in(shell, local, destination, out)?;
    let dest = s.dest;
    match step {
        Step::Discard => {
            send::discard(&mut s);
            return Ok(());
        }
        Step::Outcome => return outcome(&mut s, local, (outside, out)),
        Step::Whole | Step::Prepare | Step::Finish(_) => {}
    }
    let change = change_for(&mut s, local);
    if matches!((step, &change), (Step::Finish(_), Ok(None) | Err(_))) {
        send::discard(&mut s);
    }
    let Some(change) = change? else {
        out.note(&format!("{dest} already has the version of this computer."))?;
        return out.updated(&local.build.raw);
    };
    let changed = match step {
        Step::Prepare => {
            let prepared = prepare(&mut s, &change, fetch, out);
            if prepared.is_err() {
                send::discard(&mut s);
            }
            let (seen, decision) = prepared?;
            return out.decision(&decision, &seen);
        }
        Step::Finish(agreed) => hand_over(&mut s, &change, Some(agreed), (outside, out)),
        Step::Whole | Step::Discard | Step::Outcome => {
            whole(&mut s, &change, (fetch, outside), out)
        }
    };
    send::discard(&mut s);
    let facts = changed?;
    keep_autostart(&mut s, &facts)?;
    if facts.daemon_runs {
        if let Some(host) = saved_host(local.store, dest) {
            confirm(&change, (outside.version_through_tunnel)(&host), out)?;
        }
    }
    out.note(&format!("{dest} now has Ralphy {}.", change.offer.version))?;
    out.updated(&change.offer.version)
}

/// How the change of a command that is gone ended. It changes nothing but the part file.
fn outcome<S: HostShell>(
    s: &mut Session<'_, S>,
    local: &Local<'_>,
    (outside, out): (&Outside<'_>, &mut Report<impl Write>),
) -> Result<()> {
    let ended = send::wait_for_the_end(s, outside.wait);
    let left = ended.and_then(|()| change_for(s, local));
    send::discard(s);
    match left? {
        None => out.updated(&local.build.raw),
        Some(change) => bail!(
            "the update of {} did not start: it still has Ralphy {}",
            change.dest,
            change.from
        ),
    }
}

/// What an update changes on `dest`.
struct Change {
    dest: String,
    from: String,
    offer: Offer,
    order: Order,
}

/// The change for the host of `s`; `None` when it has the version already. Nothing on the host
/// changes.
fn change_for<S: HostShell>(s: &mut Session<'_, S>, local: &Local<'_>) -> Result<Option<Change>> {
    let dest = s.dest.to_owned();
    let facts = parse_facts(s.os, &s.run(&HostOp::Probe, b"")?.stdout);
    let ralphy = classify_describe(&s.run(&HostOp::Describe { with_token: false }, b"")?)?;
    if ralphy == RalphyOnHost::Missing {
        bail!("{dest} has no Ralphy: run `ralphy host install {dest}`");
    }
    let from = send::version_in(&s.run(&HostOp::Version, b"")?);
    let from = from.unwrap_or_else(|| "an unknown version".to_owned());
    let offer = offer(&facts, Some(&from), local).map_err(|why| anyhow!(why))?;
    let order = if ralphy.is_newer() {
        Order::Newer
    } else {
        order(&Build::parse(&from), &Build::parse(&offer.version))
    };
    if order == Order::Same {
        return Ok(None);
    }
    let change = Change {
        dest,
        from,
        offer,
        order,
    };
    // Before the upload: this answer needs no fact of the host.
    refuse_blocked(&change, version_finding(order).as_slice())?;
    Ok(Some(change))
}

/// What the operator reads before the change.
pub(crate) struct Decision {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) informs: Vec<String>,
    /// What they must agree to; `None` when the update ends nothing.
    pub(crate) asks: Option<String>,
}

/// The phases from Prepare to Hand over. The facts are the ones just before the change.
fn whole<S: HostShell>(
    s: &mut Session<'_, S>,
    change: &Change,
    (fetch, outside): (&mut impl Fetch, &Outside<'_>),
    out: &mut Report<impl Write>,
) -> Result<Checklist> {
    let (seen, decision) = prepare(s, change, fetch, out)?;
    for line in &decision.informs {
        out.note(line)?;
    }
    let asked = out.agree(&change.dest, decision.asks)?;
    hand_over(s, change, asked.then_some(&seen), (outside, out))
}

/// Send the binary, and make the decision from the facts it gives.
fn prepare<S: HostShell>(
    s: &mut Session<'_, S>,
    change: &Change,
    fetch: &mut impl Fetch,
    out: &mut Report<impl Write>,
) -> Result<(Checklist, Decision)> {
    send::prepare(s, fetch, &change.offer, out)?;
    let seen = send::checklist(s, &change.offer)?;
    let found = findings(change.order, &seen);
    refuse_blocked(change, &found)?;
    let informs = found.iter().filter(|f| f.action == Action::Inform);
    let decision = Decision {
        from: change.from.clone(),
        to: change.offer.version.clone(),
        informs: informs.map(|f| informs_of(change, *f, &seen)).collect(),
        asks: question(change, &found, &seen),
    };
    Ok((seen, decision))
}

/// Ask for the facts again, and let the new version take its place. `agreed` is what somebody
/// read before they agreed; `None` when they agreed to whatever the host has.
fn hand_over<S: HostShell>(
    s: &mut Session<'_, S>,
    change: &Change,
    agreed: Option<&Checklist>,
    (outside, out): (&Outside<'_>, &mut Report<impl Write>),
) -> Result<Checklist> {
    let now = send::checklist(s, &change.offer)?;
    refuse_blocked(change, &findings(change.order, &now))?;
    if agreed.is_some_and(|seen| more_than(seen, &now)) {
        bail!(
            "more work started on {} after you agreed, so nothing was changed. Run the update \
             again",
            change.dest
        );
    }
    out.changing(&change.dest)?;
    send::put_in_place(s, outside.wait)?;
    Ok(now)
}

pub(super) fn refuse_blocked_install(dest: &str, offer: &Offer, facts: &Checklist) -> Result<()> {
    let change = Change {
        dest: dest.to_owned(),
        from: String::new(),
        offer: offer.clone(),
        order: Order::Older,
    };
    refuse_blocked(&change, &findings(change.order, facts))
}

fn refuse_blocked(change: &Change, found: &[Finding]) -> Result<()> {
    let blocks = found.iter().filter(|f| f.action == Action::Block);
    let reasons: Vec<String> = blocks.map(|f| blocked_by(change, *f)).collect();
    if reasons.is_empty() {
        return Ok(());
    }
    bail!("{}. Nothing was changed", reasons.join("; "))
}

fn blocked_by(change: &Change, finding: Finding) -> String {
    let dest = &change.dest;
    match (finding.question, finding.known) {
        (Question::HostIsNewer, _) => format!(
            "the Ralphy on {dest} ({}) is newer than {}: update Ralphy on this computer first",
            change.from, change.offer.version
        ),
        (Question::NoSpace, true) => {
            format!("{dest} has no space to keep the old version beside the new one")
        }
        (Question::NoSpace, false) => format!("{dest} did not say how much free space it has"),
        (Question::UpdateInProgress, true) => format!("another update of {dest} is running"),
        (Question::UpdateInProgress, false) => {
            format!("{dest} did not say whether another update runs there")
        }
        (other, _) => format!("{dest} cannot be updated ({other:?})"),
    }
}

fn informs_of(change: &Change, finding: Finding, facts: &Checklist) -> String {
    let dest = &change.dest;
    match (finding.question, finding.known) {
        (Question::OtherProgram, true) => format!(
            "The daemon on {dest} runs from another folder. It moves to {}.",
            change.offer.folder
        ),
        (Question::OtherProgram, false) if facts.daemon_runs => {
            format!("It is not known from which folder the daemon on {dest} runs.")
        }
        (Question::OtherProgram, false) => format!("No daemon runs on {dest}."),
        (_, true) => format!("The daemon on {dest} does not start again after a reboot."),
        (_, false) => {
            format!("It is not known whether the daemon on {dest} starts again after a reboot.")
        }
    }
}

/// What the operator must agree to; `None` when the update ends nothing.
fn question(change: &Change, found: &[Finding], facts: &Checklist) -> Option<String> {
    let dest = &change.dest;
    let asks = found.iter().filter(|f| f.action == Action::Ask);
    let mut lines: Vec<String> = asks.map(|f| asks_about(change, *f, facts)).collect();
    let consoles = match facts.consoles {
        Some(0) => Consoles::None,
        Some(n) => Consoles::Open(n),
        None => Consoles::NotKnown,
    };
    lines.extend(consoles.ended_on(dest));
    if lines.is_empty() {
        return None;
    }
    let versions = format!(
        "{dest} changes from Ralphy {} to {}",
        change.from, change.offer.version
    );
    lines.insert(0, versions);
    Some(lines.join(". "))
}

fn asks_about(change: &Change, finding: Finding, facts: &Checklist) -> String {
    let dest = &change.dest;
    match (finding.question, finding.known) {
        (Question::HostIsNewer, _) => {
            "The two versions cannot be compared: the one that runs there can be newer".to_owned()
        }
        (Question::HasWork, true) => format!(
            "Work that did not end: {} agents in consoles, {} runs",
            facts.consoles_at_work.unwrap_or_default(),
            facts.runs.unwrap_or_default()
        ),
        (Question::HasWork, false) => {
            format!("It is not known whether something works on {dest} now")
        }
        (_, true) => format!("A person uses the ADE of {dest} now"),
        (_, false) => format!("It is not known whether a person uses the ADE of {dest} now"),
    }
}

/// An autostart entry with no daemon that runs can name the old program. The hand-over moves
/// only the entry of a daemon that runs.
pub(super) fn keep_autostart<S: HostShell>(
    s: &mut Session<'_, S>,
    before: &Checklist,
) -> Result<()> {
    if before.daemon_runs {
        return Ok(());
    }
    let now = s.run_ok(&HostOp::Installed(InstalledOp::Describe), b"")?;
    if matches!(classify_describe(&now)?, RalphyOnHost::Described(d) if d.autostart) {
        s.run_ok(&HostOp::Installed(InstalledOp::InstallAutostart), b"")?;
    }
    Ok(())
}

/// The host said that its new daemon is healthy. This computer reads the version too, the way
/// the ADE reaches the host.
fn confirm(
    change: &Change,
    answer: Result<String, String>,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let expected = &change.offer.version;
    match answer {
        Ok(version) if version == *expected => Ok(()),
        Ok(version) => bail!(
            "the daemon on {} answers as Ralphy {version}, not {expected}",
            change.dest
        ),
        Err(why) => out.note(&format!(
            "{} has the new version, but this computer does not reach its daemon: {why}.",
            change.dest
        )),
    }
}

#[cfg(test)]
pub(super) mod tests;
