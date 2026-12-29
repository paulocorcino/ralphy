//! A new Ralphy on its way to a host: the part file beside the installed binary, the facts it
//! gives, and its hand-over (ADR-0067, amendment of 2026-12-29, V4; ADR-0056 §13).

use std::io::Write;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ralphy_daemon::update_record::{UpdateRecord, UpdateResult};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use super::install::{Fetch, Offer};
use super::pair::Session;
use super::report::Report;
use super::shell::{HostOp, PartOp};
use super::ssh::{HostOutput, HostShell};
use crate::update::checklist::Checklist;

/// How often a host that was lost during its update is asked for the result. The hand-over
/// waits less than four minutes for the stop and the start of the two daemons.
const ASKS: u32 = 40;
pub(super) const BETWEEN_ASKS: Duration = Duration::from_secs(6);

/// Write the offered binary beside the installed one, and see that it runs there. The Ralphy
/// that runs on the host does not change.
pub(super) fn prepare<S: HostShell>(
    s: &mut Session<'_, S>,
    fetch: &mut impl Fetch,
    offer: &Offer,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let dest = s.dest;
    let bytes = fetch.binary(&offer.source, offer.target)?;
    let expected = format!("{:x}", Sha256::digest(&bytes));
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "a size shown in MB with one decimal; a loss above 2^53 bytes is far below it"
    )]
    out.note(&format!(
        "Sending Ralphy {} for {} from {} to {dest} ({:.1} MB).",
        offer.version,
        offer.target,
        offer.source.describe(),
        bytes.len() as f64 / 1_048_576.0
    ))?;
    let written = s.run_ok(&HostOp::WriteBinary, &bytes)?;
    match printed_hash(&written.stdout) {
        Some(hash) if hash == expected => {}
        Some(hash) => bail!(
            "the copy on {dest} is not the binary that was sent (expected {expected}, \
             the host computed {hash}), so nothing was replaced"
        ),
        None => bail!(
            "{dest} did not print the hash of the copy, so nothing was replaced: {}",
            written.stdout.trim()
        ),
    }
    let printed = s.run_ok(&HostOp::Part(PartOp::Version), b"")?;
    match version_in(&printed) {
        Some(version) if version == offer.version => Ok(()),
        _ => bail!(
            "the copy on {dest} does not run as Ralphy {}, so nothing was replaced: {}",
            offer.version,
            printed.stdout.trim()
        ),
    }
}

/// The hash the host printed: the first word of the last line, from
/// `sha256sum`, `shasum -a 256` or `Get-FileHash`.
fn printed_hash(stdout: &str) -> Option<String> {
    let line = stdout.lines().rev().find(|l| !l.trim().is_empty())?;
    let hash = line.split_whitespace().next()?;
    (hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
}

/// The version that `ralphy --version` printed. A login shell can print a banner first.
pub(super) fn version_in(said: &HostOutput) -> Option<String> {
    let mut lines = said.stdout.lines().rev();
    lines
        .find_map(|line| line.trim().strip_prefix("ralphy "))
        .map(str::to_owned)
}

/// The facts of the host, from the binary that was prepared there.
pub(super) fn checklist<S: HostShell>(s: &mut Session<'_, S>, offer: &Offer) -> Result<Checklist> {
    checklist_if_any(s)?.with_context(|| {
        format!(
            "nothing was replaced on {}: Ralphy {} cannot take the place of another version, \
             only a later release can",
            s.dest, offer.version
        )
    })
}

/// [`checklist`]; `None` when the prepared version is too old to give one.
pub(super) fn checklist_if_any<S: HostShell>(s: &mut Session<'_, S>) -> Result<Option<Checklist>> {
    let said = s.run(&HostOp::Part(PartOp::Checklist), b"")?;
    if said.stderr.contains("unexpected argument") {
        return Ok(None);
    }
    json_of(&said)
        .map(Some)
        .with_context(|| format!("reading the checklist of {}", s.dest))
}

fn json_of<T: DeserializeOwned>(said: &HostOutput) -> Result<T> {
    if !said.ok() {
        bail!("{}", said.stderr.trim());
    }
    let mut lines = said.stdout.lines().rev();
    let last = lines.find(|line| !line.trim().is_empty());
    serde_json::from_str(last.unwrap_or_default()).context("the answer is not the expected JSON")
}

/// Let the prepared binary take its place and start the daemon again. The update on the host
/// does not need this connection: when it is lost, the host is asked for the result.
pub(super) fn put_in_place<S: HostShell>(s: &mut Session<'_, S>, wait: &dyn Fn()) -> Result<()> {
    let earlier = last_update(s)?;
    let lost = match s.run(&HostOp::Part(PartOp::TakePlace), b"") {
        Ok(said) if said.ok() => return Ok(()),
        Ok(said) => bail!("{}", failure_of(&said)),
        Err(lost) => lost,
    };
    for _ in 0..ASKS {
        wait();
        let Ok(Some(update)) = last_update(s) else {
            continue;
        };
        if Some(&update.writer) == earlier.as_ref().map(|update| &update.writer) {
            continue;
        }
        match update.result {
            Some(result) if result.healthy => return Ok(()),
            Some(result) => bail!("{}", why_of(result)),
            None => {}
        }
    }
    Err(lost.context(format!(
        "the connection to {} was lost during the update, and its result is not known",
        s.dest
    )))
}

/// Wait while the last update of the host runs. An error says why it went back. With no record
/// to read, the version of the host is the answer.
pub(super) fn wait_for_the_end<S: HostShell>(
    s: &mut Session<'_, S>,
    wait: &dyn Fn(),
) -> Result<()> {
    for _ in 0..ASKS {
        let last = match last_update(s) {
            Ok(last) => last,
            Err(e) => {
                tracing::debug!(error = %format!("{e:#}"), "the host has no part file to ask");
                return Ok(());
            }
        };
        match last.map(|update| update.result) {
            Some(None) => wait(),
            Some(Some(result)) if !result.healthy => bail!("{}", why_of(result)),
            Some(Some(_)) | None => return Ok(()),
        }
    }
    bail!("the update of {} did not end", s.dest)
}

fn why_of(result: UpdateResult) -> String {
    let no_reason = || "the new version does not run, and the host did not say why".to_owned();
    result.why.unwrap_or_else(no_reason)
}

fn last_update<S: HostShell>(s: &mut Session<'_, S>) -> Result<Option<UpdateRecord>> {
    json_of(&s.run(&HostOp::Part(PartOp::LastUpdate), b"")?)
}

/// What the command on the host said last, without the word that starts each error.
fn failure_of(said: &HostOutput) -> String {
    let text = said.stderr.trim();
    text.strip_prefix("Error: ").unwrap_or(text).to_owned()
}

/// Remove the part file. One that stays costs only space, and the next update replaces it.
pub(super) fn discard<S: HostShell>(s: &mut Session<'_, S>) {
    if let Err(e) = s.run_ok(&HostOp::DiscardPart, b"") {
        tracing::warn!(error = %format!("{e:#}"), "the part file stays on the host");
    }
}
