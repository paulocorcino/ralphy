//! `ralphy host refresh-token`: read the access token of a known host again over SSH, and
//! save it (ADR-0109 D6). The token goes from the host to the sealed file of this store, and
//! no text or error holds it.

use std::io::Write;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use ralphy_daemon::peer::{self, PeerDescriptor};

use super::super::checks::{classify_describe, RalphyOnHost};
use super::super::report::Report;
use super::super::shell::HostOp;
use super::super::ssh::{HostOutput, HostShell};
use super::replace_key::on_host;

/// The host answered, and asking it again cannot give a token that helps.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct HostKeepsToken(String);

/// The host answered with the access token that is saved here. Asking again later may
/// give a new one.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct TokenUnchanged(String);

/// The longest access token that a host can give.
const MAX_TOKEN: usize = 512;

/// Reads the access token of `host` with the describe step, and saves it. `shell_for` opens
/// a shell to a destination.
pub(crate) fn refresh_token<S: HostShell>(
    store: &Path,
    host: &PeerDescriptor,
    shell_for: impl FnOnce(&str) -> Result<S>,
    out: &mut Report<impl Write>,
) -> Result<()> {
    let name = host.name.as_str();
    let tunnel = host
        .tunnel_spec()
        .with_context(|| format!("{name} is not reached through a tunnel"))?;
    ensure!(
        !host.token.is_empty(),
        "the saved access token of {name} does not open: add the host again"
    );
    let mut token = None;
    let mut shell = shell_for(&tunnel.destination)?;
    on_host(&mut shell, store, &tunnel, |s| {
        let described = s.run(&HostOp::Describe { with_token: true }, b"")?;
        token = Some(new_token(host, &described)?);
        Ok(())
    })?;
    let token = token.context("the host was not asked")?;
    ensure!(
        peer::replace_token(store, host, &token)?,
        "{name} was changed or removed on this computer meanwhile, so nothing was saved"
    );
    out.note(&format!("Saved the new access token of {name}."))
}

/// The token in `described`, when the daemon of `host` gave it and it is a new one.
fn new_token(host: &PeerDescriptor, described: &HostOutput) -> Result<String> {
    let name = host.name.as_str();
    // The store of the host can be closed to an SSH session: on Windows, DPAPI may not open
    // for a sign-in with a key (ADR-0109 D5).
    let ralphy = classify_describe(described).map_err(|e| HostKeepsToken(format!("{e:#}")))?;
    let RalphyOnHost::Described(d) = ralphy else {
        bail!("{name} has no Ralphy that this version can ask");
    };
    if d.daemon_id.as_deref() != Some(host.daemon_id.as_str()) {
        let why = format!("another daemon answers on {name}: add the host again");
        return Err(HostKeepsToken(why).into());
    }
    let token = d
        .token
        .with_context(|| format!("the daemon on {name} has no access token"))?;
    if token == host.token {
        let why = format!("{name} still has the access token that is saved here");
        return Err(TokenUnchanged(why).into());
    }
    // It goes into a request header, and each request then carries it.
    ensure!(
        !token.is_empty()
            && token.len() <= MAX_TOKEN
            && token.bytes().all(|b| b.is_ascii_graphic()),
        "{name} gave an access token that is not valid"
    );
    Ok(token)
}

#[cfg(test)]
mod tests;
