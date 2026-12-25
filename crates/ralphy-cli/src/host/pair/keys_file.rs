//! What Ralphy changes in the authorized keys file of a host. Other people have lines
//! there, and a step can run with no person present: when Ralphy is not sure, it changes
//! nothing and says why.

use anyhow::{bail, ensure, Result};
use ralphy_daemon::peer::key::replacement::DamagedKeys;
use sha2::{Digest, Sha256};

use super::super::shell::{good_copy, keys_path, HostOp, HostOs, KEYS_CHANGED, KEYS_DAMAGED};
use super::super::ssh::HostShell;
use super::Session;

/// How many times Ralphy reads a keys file that changes each time.
const TRIES: usize = 3;

/// Which keys file the account has: an administrator on Windows has another one.
fn is_admin<S: HostShell>(s: &mut Session<'_, S>) -> Result<bool> {
    if s.os != HostOs::Windows {
        return Ok(false);
    }
    let probe = s.run(&HostOp::Probe, b"")?;
    Ok(probe.stdout.contains("S-1-5-32-544"))
}

/// The keys file of the account: its path and its text.
pub(super) struct KeysFile {
    admin: bool,
    pub(super) path: &'static str,
    pub(super) text: String,
}

/// Reads the keys file. It fails when the text has bytes that are not UTF-8: Ralphy could
/// not write them back, nor copy the options of a line.
pub(super) fn read<S: HostShell>(s: &mut Session<'_, S>) -> Result<KeysFile> {
    let admin = is_admin(s)?;
    read_of(s, admin)
}

fn read_of<S: HostShell>(s: &mut Session<'_, S>, admin: bool) -> Result<KeysFile> {
    let path = keys_path(s.os, admin);
    let text = s.run_ok(&HostOp::ReadKeys { admin }, b"")?.stdout;
    ensure!(
        !text.contains(char::REPLACEMENT_CHARACTER),
        "the file {path} on {} has text that is not UTF-8, so Ralphy does not change it",
        s.dest
    );
    Ok(KeysFile { admin, path, text })
}

/// Adds each line of `lines` that `file` does not have.
pub(super) fn add_lines<S: HostShell>(
    s: &mut Session<'_, S>,
    file: &KeysFile,
    lines: &[String],
) -> Result<()> {
    let is_there = |line: &&String| file.text.lines().any(|there| there == line.as_str());
    let missing: String = lines
        .iter()
        .filter(|line| !is_there(line))
        .flat_map(|line| [line.as_str(), "\n"])
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let op = HostOp::AppendKey {
        admin: file.admin,
        bytes: missing.len(),
        unless: None,
    };
    let done = s.run(&op, missing.as_bytes())?;
    ensure!(
        done.ok(),
        "could not add a line to the file {} on {}: {}",
        file.path,
        s.dest,
        done.stderr.trim()
    );
    Ok(())
}

/// What [`remove_key`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyLine {
    Removed,
    /// This keys file has no line of the key.
    NotIn(&'static str),
}

/// The last write of [`remove_key`] failed.
#[derive(Debug, thiserror::Error)]
#[error(
    "the file {path} on {dest} can be damaged, and {} there has its whole text",
    .keys.copy
)]
pub(super) struct Damaged {
    path: &'static str,
    dest: String,
    pub(super) keys: DamagedKeys,
}

fn sha256_hex(text: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(text))
}

/// Fails unless the keys file has one of the whole texts of `damaged`.
pub(super) fn ensure_whole<S: HostShell>(
    s: &mut Session<'_, S>,
    damaged: &DamagedKeys,
) -> Result<()> {
    let file = read(s)?;
    if damaged.whole.contains(&sha256_hex(&file.text)) {
        return Ok(());
    }
    Err(damaged_file(s, file.path, damaged.clone()))
}

fn damaged_file<S: HostShell>(
    s: &Session<'_, S>,
    path: &'static str,
    keys: DamagedKeys,
) -> anyhow::Error {
    let dest = s.dest.to_owned();
    Damaged { path, dest, keys }.into()
}

/// Deletes every line that holds the key `body`. When the file is not the one that was
/// read, it is read again.
pub(super) fn remove_key<S: HostShell>(s: &mut Session<'_, S>, body: &str) -> Result<KeyLine> {
    let admin = is_admin(s)?;
    for _ in 0..TRIES {
        let file = read_of(s, admin)?;
        let Some(rest) = without_key_line(&file.text, body) else {
            return Ok(KeyLine::NotIn(file.path));
        };
        let op = HostOp::WriteKeys {
            admin,
            bytes: rest.len(),
            was: Sha256::digest(&file.text).into(),
        };
        let done = s.run(&op, rest.as_bytes())?;
        let said = done.stderr.trim();
        match done.code {
            Some(0) => return Ok(KeyLine::Removed),
            Some(KEYS_CHANGED) => {}
            Some(KEYS_DAMAGED) => {
                let keys = DamagedKeys {
                    copy: good_copy(said).unwrap_or(said).to_owned(),
                    whole: [sha256_hex(&file.text), sha256_hex(&rest)],
                };
                return Err(damaged_file(s, file.path, keys));
            }
            Some(_) | None => bail!(
                "could not remove a line from the file {} on {}: {said}",
                file.path,
                s.dest
            ),
        }
    }
    bail!(
        "the file {} on {} was not the text that Ralphy read, {TRIES} times, so Ralphy did not \
         change it",
        keys_path(s.os, admin),
        s.dest
    )
}

/// `text` without every line that holds `body` as one whole field. A key line
/// may start with options (`restrict,port-forwarding ssh-ed25519 …`), so the
/// body is not always the second field; a longer key that only contains the
/// body is kept. Line endings are kept byte for byte. `None` when no line
/// matched.
pub(super) fn without_key_line(text: &str, body: &str) -> Option<String> {
    let mut kept = String::with_capacity(text.len());
    let mut dropped = false;
    for line in text.split_inclusive('\n') {
        if line.split_whitespace().any(|field| field == body) {
            dropped = true;
        } else {
            kept.push_str(line);
        }
    }
    dropped.then_some(kept)
}
