//! The Windows account, asked from WSL through the Ralphy binary for Windows (ADR-0109 D4 item
//! 3). The Windows daemon writes where its binary is; a store in WSL keeps the folder of that
//! file, so each process that opens the store finds the binary, also one with no
//! `--peer-store`. The binary is never looked up on a `PATH`.

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use zeroize::Zeroizing;

use super::protocol::{self, Verb, CAP, VERSION};
use super::{child, dpapi};
use crate::owner_only;

/// The argument that makes `ralphy` answer one question. No help lists it.
pub(in crate::sealed) const COMMAND: &str = "seal-bytes";
/// In the peer store of the Windows daemon: one line, the absolute path of its binary.
const PATH_FILE: &str = "windows-binary";
/// In the store of a daemon in WSL: one line, the folder where [`PATH_FILE`] is.
const FOLDER_FILE: &str = "windows-binary-folder";
/// The time to make a store key: the start of the daemon waits for it, and has another way.
const TO_MAKE: Duration = Duration::from_secs(10);
/// The time to open one: there is no other way, and the first start of a Windows program from
/// WSL can be slow.
const TO_OPEN: Duration = Duration::from_secs(30);

/// What this module needs from the system; a test gives its own.
#[derive(Clone)]
struct Host {
    is_wsl: bool,
    /// The folder where WSL mounts each Windows drive.
    drives: PathBuf,
    to_make: Duration,
    to_open: Duration,
}

impl Host {
    fn this() -> Host {
        #[cfg(test)]
        if let Some(fake) = fake::current() {
            return fake;
        }
        Host {
            is_wsl: is_wsl(),
            drives: PathBuf::from("/mnt"),
            to_make: TO_MAKE,
            to_open: TO_OPEN,
        }
    }
}

/// `WSL_DISTRO_NAME` is absent in a session over SSH, so the kernel says it.
fn is_wsl() -> bool {
    cfg!(target_os = "linux")
        && std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|release| release.to_ascii_lowercase().contains("microsoft"))
}

/// The binary side: reads one question from `input` and writes only the answer to `output`.
/// Returns whether it did what it was asked.
pub(in crate::sealed) fn answer_one(
    input: impl Read,
    mut output: impl Write,
) -> std::io::Result<bool> {
    let limit = CAP + 1;
    let mut question = Zeroizing::new(Vec::with_capacity(limit));
    input
        .take(u64::try_from(limit).unwrap_or(u64::MAX))
        .read_to_end(&mut question)?;
    let (answer, done) = protocol::answer(VERSION, &question, |verb, bytes| match verb {
        Verb::Protect => dpapi::protect_for_wsl(bytes),
        Verb::Open => dpapi::open_for_wsl(bytes),
    });
    output.write_all(&answer)?;
    output.flush()?;
    Ok(done)
}

/// Writes that `binary` is the Ralphy binary for Windows, next to the peer descriptors of the
/// Windows store `store`.
pub(in crate::sealed) fn write_path_file(store: &Path, binary: &Path) -> Result<()> {
    let binary = binary
        .to_str()
        .with_context(|| format!("{} is not text", binary.display()))?;
    write_line(&store.join("peers"), PATH_FILE, binary)
}

/// Keeps in `store` the folder of `peer_store` with the path of the Ralphy binary for Windows.
/// A folder that has no such path now changes nothing: the one that is kept can be good.
pub(in crate::sealed) fn keep_folder(store: &Path, peer_store: &Path) -> Result<()> {
    let folder = std::path::absolute(peer_store.join("peers"))
        .with_context(|| format!("reading the path {}", peer_store.display()))?;
    if !Host::this().is_wsl || !folder.join(PATH_FILE).is_file() {
        return Ok(());
    }
    let folder = folder
        .to_str()
        .with_context(|| format!("{} is not text", folder.display()))?;
    if read_line(&store.join(FOLDER_FILE)).is_ok_and(|kept| kept == folder) {
        return Ok(());
    }
    write_line(store, FOLDER_FILE, folder)
}

fn write_line(folder: &Path, name: &str, line: &str) -> Result<()> {
    owner_only::create_owner_only_dir(folder)?;
    owner_only::write_owner_only(&folder.join(name), format!("{line}\n").as_bytes())
}

fn read_line(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("the file {} cannot be read: {e}", path.display()))?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// Whether a store key of `store` can be made with the Windows account: only in WSL, with the
/// path of a Ralphy binary for Windows.
pub(super) fn is_offered(store: &Path) -> bool {
    Host::this().is_wsl && path_file_of(store).is_ok_and(|file| file.is_file())
}

fn path_file_of(store: &Path) -> Result<PathBuf, String> {
    let folder = read_line(&store.join(FOLDER_FILE))
        .map_err(|e| format!("this store does not say where Ralphy on Windows is: {e}"))?;
    let file = Path::new(&folder).join(PATH_FILE);
    if file.is_absolute() {
        Ok(file)
    } else {
        Err("this store does not say where Ralphy on Windows is".to_owned())
    }
}

pub(super) fn protect(store: &Path, plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let host = Host::this();
    ask(store, &host, (Verb::Protect, plain), host.to_make)
}

pub(super) fn unprotect(store: &Path, protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let host = Host::this();
    ask(store, &host, (Verb::Open, protected), host.to_open)
}

fn ask(
    store: &Path,
    host: &Host,
    (verb, bytes): (Verb, &[u8]),
    limit: Duration,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let named = read_line(&path_file_of(store)?)?;
    let binary = path_in_wsl(&host.drives, &named)
        .ok_or_else(|| format!("{named} is not the path of a program on a Windows drive"))?;
    if !binary.is_file() {
        return Err(format!("Ralphy on Windows is not at {}", binary.display()));
    }
    let mut command = Command::new(&binary);
    command.arg(COMMAND);
    // Windows cannot use a folder of the distribution, and says so on stderr.
    if let Some(folder) = binary.parent() {
        command.current_dir(folder);
    }
    let cap = u64::try_from(CAP).unwrap_or(u64::MAX);
    let ended = child::ended(command, Some(&protocol::question(verb, bytes)), limit, cap)?;
    let read = protocol::read_answer(&ended.stdout).unwrap_or_else(|| {
        Err(format!(
            "it does not know this request ({})",
            ended.failure()
        ))
    });
    read.map_err(|why| format!("Ralphy on Windows, at {}, refused: {why}", binary.display()))
}

/// `named`, the absolute path of a file on a Windows drive, as a path below `drives`.
fn path_in_wsl(drives: &Path, named: &str) -> Option<PathBuf> {
    let plain = named.strip_prefix(r"\\?\").unwrap_or(named);
    let (drive, rest) = plain.split_once(r":\")?;
    let is_drive = drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic());
    let path = drives.join(drive.to_ascii_lowercase());
    (is_drive && !rest.is_empty()).then(|| path.join(rest.replace('\\', "/")))
}
