//! `ralphy host update`: bring a paired host to the version of this computer (ADR-0067,
//! amendment of 2026-12-29, V4–V7).

use std::io::Write;

use anyhow::{Context, Result};
use ralphy_daemon::peer::key::NewKey;
use ralphy_daemon::peer::PeerDescriptor;
use ralphy_release::{order, Build, Order};

use super::checks::{classify_describe, parse_facts, RalphyOnHost};
use super::install::{offer, Fetch, Offer};
use super::pair::{saved_host, sign_in, Destination, Local, Session};
use super::report::Report;
use super::send;
use super::shell::{HostOp, InstalledOp};
use super::ssh::HostShell;
use super::update_rule::{findings, more_than, version_finding, Action, Finding};
use crate::update::checklist::Checklist;
use words::Plain;

pub(super) mod words;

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
    /// Only read how the change to this version ended: the command that made it is gone.
    Outcome(String),
}

pub(crate) fn update(
    shell: &mut impl HostShell,
    local: &Local<'_>,
    (destination, step): (
        Destination<'_, impl FnOnce(&NewKey<'_>) -> Result<()>>,
        &Step,
    ),
    outside: (&mut impl Fetch, &Outside<'_>),
    out: &mut Report<impl Write>,
) -> Result<()> {
    let name = name_of(local, destination.dest);
    run(shell, local, (destination, step, &name), outside, out)
        .map_err(|e| words::in_plain_words(&name, e))
}

/// The name of the paired host that is saved at `dest`, as the operator knows it.
fn name_of(local: &Local<'_>, dest: &str) -> String {
    saved_host(local.store, dest).map_or_else(|| dest.to_owned(), |host| host.name)
}

fn run(
    shell: &mut impl HostShell,
    local: &Local<'_>,
    (destination, step, name): (
        Destination<'_, impl FnOnce(&NewKey<'_>) -> Result<()>>,
        &Step,
        &str,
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
        Step::Outcome(sent) => return outcome(&mut s, (name, sent), (outside, out)),
        Step::Whole | Step::Prepare | Step::Finish(_) => {}
    }
    let change = change_for(&mut s, name, local);
    if matches!((step, &change), (Step::Finish(_), Ok(None) | Err(_))) {
        send::discard(&mut s);
    }
    let Some(change) = change? else {
        out.note(&format!("{name} already has this version."))?;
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
        Step::Whole | Step::Discard | Step::Outcome(_) => {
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
    out.note(&format!("{name} now has Ralphy {}.", change.offer.version))?;
    out.updated(&change.offer.version)
}

/// How the change to the version `sent` ended, whose command is gone. This computer can have
/// another version by now. It changes nothing but the part file.
fn outcome<S: HostShell>(
    s: &mut Session<'_, S>,
    (name, sent): (&str, &str),
    (outside, out): (&Outside<'_>, &mut Report<impl Write>),
) -> Result<()> {
    let ended = send::wait_for_the_end(s, outside.wait);
    let now = ended.and_then(|()| s.run(&HostOp::Version, b""));
    send::discard(s);
    let now = send::version_in(&now?).unwrap_or_else(unknown_version);
    if now == sent {
        return out.updated(sent);
    }
    Err(Plain(format!("the update did not start. {name} still has {now}")).into())
}

fn unknown_version() -> String {
    "an unknown version".to_owned()
}

/// What an update changes on the host `name`.
struct Change {
    name: String,
    from: String,
    offer: Offer,
    order: Order,
}

/// The change for the host of `s`; `None` when it has the version already. Nothing on the host
/// changes.
fn change_for<S: HostShell>(
    s: &mut Session<'_, S>,
    name: &str,
    local: &Local<'_>,
) -> Result<Option<Change>> {
    let facts = parse_facts(s.os, &s.run(&HostOp::Probe, b"")?.stdout);
    let ralphy = classify_describe(&s.run(&HostOp::Describe { with_token: false }, b"")?)?;
    if ralphy == RalphyOnHost::Missing {
        let install = format!("run `ralphy host install {}`", s.dest);
        return Err(Plain(format!("{name} has no Ralphy. To install it, {install}")).into());
    }
    let from = send::version_in(&s.run(&HostOp::Version, b"")?);
    let from = from.unwrap_or_else(unknown_version);
    let offer = offer(&facts, Some(&from), local).map_err(Plain)?;
    let order = if ralphy.is_newer() {
        Order::Newer
    } else {
        order(&Build::parse(&from), &Build::parse(&offer.version))
    };
    if order == Order::Same {
        return Ok(None);
    }
    let change = Change {
        name: name.to_owned(),
        from,
        offer,
        order,
    };
    // Before the upload: these answers need no fact of the host.
    refuse_blocked(&change, version_finding(order).as_slice())?;
    send::refuse_too_old(&change.offer)?;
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
    out.note(&words::versions(&change.name, &decision))?;
    for line in &decision.informs {
        out.note(line)?;
    }
    let asked = out.agree(&change.name, decision.asks)?;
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
        informs: informs
            .map(|f| words::informs_of(change, *f, &seen))
            .collect(),
        asks: words::question(&change.name, &found, &seen),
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
        return Err(words::more_work(&change.name).into());
    }
    // Another computer can send its version to the same part file.
    if now.version != change.offer.version {
        return Err(words::another_computer(&change.name, &now.version));
    }
    out.changing()?;
    send::put_in_place(s, &change.name, outside.wait)?;
    Ok(now)
}

pub(super) fn refuse_blocked_install(dest: &str, offer: &Offer, facts: &Checklist) -> Result<()> {
    let change = Change {
        name: dest.to_owned(),
        from: String::new(),
        offer: offer.clone(),
        order: Order::Older,
    };
    refuse_blocked(&change, &findings(change.order, facts))
}

fn refuse_blocked(change: &Change, found: &[Finding]) -> Result<()> {
    let mut blocks = found.iter().filter(|f| f.action == Action::Block);
    match blocks.next() {
        Some(first) => Err(words::blocked_by(&change.name, *first).into()),
        None => Ok(()),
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
        Ok(version) => {
            let text = format!("{} still answers with {version}", change.name);
            Err(Plain(text)).with_context(|| format!("expected {expected}"))
        }
        Err(why) => out.note(&format!(
            "{} has the new version, but this computer cannot connect to it: {why}.",
            change.name
        )),
    }
}

#[cfg(test)]
pub(super) mod tests;
