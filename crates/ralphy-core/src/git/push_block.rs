//! The git settings that stop a push to another machine from a process and
//! every child it starts, whatever text starts the push (ADR-0072 D6).

use std::path::Path;

use anyhow::{bail, Context, Result};

use super::raw;

/// The environment variable that carries the block. `git -c` uses it too, and
/// adds its own settings to it. Not `GIT_CONFIG_COUNT`: a vendor CLI that hides
/// variables with `KEY` in their name would leave a count with no keys, and
/// then every `git` fails (measured with git 2.34.1 and 2.50.1).
pub const PUSH_BLOCK_ENV: &str = "GIT_CONFIG_PARAMETERS";

/// The scheme that replaces the address of a push. Git has no helper for it,
/// so it stops with an error that names the scheme.
const BLOCKED: &str = "url.ralphy-blocks-agent-push://";

/// The start of every address of another machine that a repo does not have to
/// configure first.
const ANY_REMOTE: [&str; 5] = ["https://", "http://", "ssh://", "git://", "git@"];

/// The value of [`PUSH_BLOCK_ENV`] for a session in `repo`, added to the value
/// the process has. A fetch, a clone and a push to a local folder still work.
pub fn push_block(repo: &Path, inherited: Option<&str>) -> Result<String> {
    Ok(block_value(&remote_addresses(repo)?, inherited))
}

/// `inherited` without this module's settings, or `None` when none is left.
pub fn without_push_block(inherited: &str) -> Option<String> {
    let kept: Vec<&str> = quoted_settings(inherited)
        .filter(|setting| !setting.contains(BLOCKED))
        .collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

/// An address of a remote, as the config has it.
#[derive(Debug, PartialEq, Eq)]
enum Address {
    Fetch(String),
    PushOnly(String),
}

impl Address {
    fn fetched(&self) -> Option<&str> {
        match self {
            Address::Fetch(url) => Some(url),
            Address::PushOnly(_) => None,
        }
    }
}

fn remote_addresses(repo: &Path) -> Result<Vec<Address>> {
    let pattern = r"^remote\..*\.(url|pushurl)$";
    let out = raw(repo, &["config", "-z", "--get-regexp", pattern])?;
    // Exit code 1 means that no remote is configured.
    if !out.status.success() && out.status.code() != Some(1) {
        bail!(
            "could not read the remotes of {}: {}",
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let listed = String::from_utf8(out.stdout).context("a remote address is not UTF-8")?;
    Ok(listed.split('\0').filter_map(address).collect())
}

/// One `<key>\n<value>` record of `git config -z`.
fn address(record: &str) -> Option<Address> {
    let (key, value) = record.split_once('\n')?;
    let value = value.to_owned();
    Some(if key.ends_with(".pushurl") {
        Address::PushOnly(value)
    } else {
        Address::Fetch(value)
    })
}

/// Git uses the rule with the longest match, so each remote also gets a rule
/// with its whole address: it wins over a `pushInsteadOf` of the operator.
fn block_value(remotes: &[Address], inherited: Option<&str>) -> String {
    let fetched: Vec<&str> = remotes.iter().filter_map(Address::fetched).collect();
    let inherited = inherited.filter(|v| !v.is_empty()).map(str::to_owned);
    let any = ANY_REMOTE.map(|start| setting("pushinsteadof", start));
    let named = remotes.iter().filter_map(|r| remote_setting(r, &fetched));
    let settings: Vec<String> = inherited.into_iter().chain(any).chain(named).collect();
    settings.join(" ")
}

/// Git reads only `insteadOf` for a `pushurl`, and that rule also changes a
/// fetch, so a `pushurl` that starts the address of a fetch gets no block.
fn remote_setting(remote: &Address, fetched: &[&str]) -> Option<String> {
    match remote {
        Address::Fetch(url) => leaves_this_machine(url).then(|| setting("pushinsteadof", url)),
        Address::PushOnly(url) => {
            let only_pushed = !fetched.iter().any(|f| f.starts_with(url.as_str()));
            (leaves_this_machine(url) && only_pushed).then(|| setting("insteadof", url))
        }
    }
}

/// One setting in the quoted form git reads from [`PUSH_BLOCK_ENV`].
fn setting(name: &str, value: &str) -> String {
    format!("'{BLOCKED}.{name}={}'", value.replace('\'', r"'\''"))
}

/// The settings of a [`PUSH_BLOCK_ENV`] value, each with its quotes: a space
/// separates two of them only outside the quotes.
fn quoted_settings(value: &str) -> impl Iterator<Item = &str> {
    let (mut quoted, mut escaped) = (false, false);
    value
        .split(move |c| {
            let literal = std::mem::replace(&mut escaped, c == '\\' && !quoted);
            quoted ^= c == '\'' && !literal;
            c == ' ' && !quoted
        })
        .filter(|s| !s.is_empty())
}

/// Git's own test: an address with no scheme is a host only when a colon comes
/// before the first slash, and on Windows `c:` is a drive.
fn leaves_this_machine(url: &str) -> bool {
    if let Some((scheme, _)) = url.split_once("://") {
        return !scheme.eq_ignore_ascii_case("file");
    }
    let Some((host, _)) = url.split_once(':') else {
        return false;
    };
    let drive = cfg!(windows) && host.len() == 1;
    !drive && !host.contains(['/', '\\'])
}

#[cfg(test)]
mod tests;
