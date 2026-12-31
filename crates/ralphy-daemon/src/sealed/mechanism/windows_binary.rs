//! The Windows account, asked from WSL through the Ralphy binary for Windows (ADR-0109 D4 item
//! 3). The Windows daemon writes where its binary is; a store in WSL keeps the folder of that
//! file, so each process that opens the store finds the binary, also one with no
//! `--peer-store`. The binary is never looked up on a `PATH`.

#[cfg(test)]
pub(crate) mod fake;
mod interop;
#[cfg(test)]
mod tests;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use zeroize::Zeroizing;

use super::child::{self, NotEnded};
use super::dpapi;
use super::protocol::{self, NoBytes, Verb, CAP, VERSION};
use crate::owner_only;
use crate::sealed::error::WindowsAccountError::{self, NoAnswer, NotStarted, Refused};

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
    /// The other ways from WSL to Windows, for a question that got no answer.
    other_sockets: fn(&Host) -> Vec<PathBuf>,
    /// The folder where WSL keeps those sockets.
    sockets: PathBuf,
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
            other_sockets: |host| interop::others(&host.sockets),
            sockets: PathBuf::from(interop::FOLDER),
        }
    }
}

/// `WSL_DISTRO_NAME` is absent in a session over SSH, so the kernel says it.
fn is_wsl() -> bool {
    cfg!(target_os = "linux")
        && std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|release| is_wsl_kernel(&release))
}

/// WSL 1 writes `Microsoft` in the release of its kernel, and WSL 2 `microsoft`.
fn is_wsl_kernel(release: &str) -> bool {
    release.to_ascii_lowercase().contains("microsoft")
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

type Answered = Result<Zeroizing<Vec<u8>>, WindowsAccountError>;

pub(super) fn protect(store: &Path, plain: &[u8]) -> Answered {
    let host = Host::this();
    let binary = binary_of(store, &host).map_err(NotStarted)?;
    ask(&binary, None, (Verb::Protect, plain), host.to_make)
}

pub(super) fn unprotect(store: &Path, protected: &[u8]) -> Answered {
    let host = Host::this();
    let binary = binary_of(store, &host).map_err(NotStarted)?;
    let until = Instant::now() + host.to_open;
    let others = (host.other_sockets)(&host);
    let mut left = others.len();
    let mut answered = ask(&binary, None, (Verb::Open, protected), share(until, left));
    for socket in &others {
        if !matches!(answered, Err(NoAnswer(_))) {
            break;
        }
        left -= 1;
        tracing::info!(socket = %socket.display(), "asking Windows again through another socket");
        let again = ask(
            &binary,
            Some(socket),
            (Verb::Open, protected),
            share(until, left),
        );
        // Of failures with no answer, the first is the one to repair.
        if !matches!(again, Err(NoAnswer(_))) {
            answered = again;
        }
    }
    answered
}

/// The time for one question: half of what is left until `until` while `left` other sockets
/// wait for their turn, so one that hangs leaves time for them.
fn share(until: Instant, left: usize) -> Duration {
    let time = until.saturating_duration_since(Instant::now());
    if left == 0 {
        time
    } else {
        time / 2
    }
}

/// Asks `binary` one question, through the interop socket `socket` of WSL when one is given.
fn ask(
    binary: &Path,
    socket: Option<&Path>,
    (verb, bytes): (Verb, &[u8]),
    limit: Duration,
) -> Answered {
    let mut command = Command::new(binary);
    command.arg(COMMAND);
    if let Some(socket) = socket {
        command.env(interop::VARIABLE, socket);
    }
    // Windows cannot use a folder of the distribution, and says so on stderr.
    if let Some(folder) = binary.parent() {
        command.current_dir(folder);
    }
    let cap = u64::try_from(CAP).unwrap_or(u64::MAX);
    let ended =
        child::ended(command, Some(&protocol::question(verb, bytes)), limit, cap).map_err(|e| {
            match e {
                NotEnded::NotStarted(why) => NotStarted(why),
                NotEnded::Stopped(why) => NoAnswer(why),
            }
        })?;
    let said = |why: &dyn std::fmt::Display| format!("{why} ({})", binary.display());
    match (protocol::read_answer(&ended.stdout), ended.failure()) {
        (Ok(bytes), None) => Ok(bytes),
        (Err(NoBytes::Refused(why)), _) => Err(Refused(said(&why))),
        (Err(NoBytes::Unknown(why)), None) => Err(NoAnswer(said(&why))),
        (Err(NoBytes::Unknown(why)), Some(failure)) => Err(NoAnswer(format!("{why}: {failure}"))),
        (Ok(_), Some(failure)) => Err(NoAnswer(failure)),
    }
}

/// The Ralphy binary for Windows of `store`, as a file that WSL can start.
fn binary_of(store: &Path, host: &Host) -> Result<PathBuf, String> {
    let named = read_line(&path_file_of(store)?)?;
    let binary = path_in_wsl(&host.drives, &named)
        .ok_or_else(|| format!("{named} is not the path of a program on a Windows drive"))?;
    if binary.is_file() {
        Ok(binary)
    } else {
        Err(format!("it is not at {}", binary.display()))
    }
}

/// `named`, the absolute path of a file on a Windows drive, as a path below `drives`. A part that
/// goes up could leave the drives.
fn path_in_wsl(drives: &Path, named: &str) -> Option<PathBuf> {
    let plain = named.strip_prefix(r"\\?\").unwrap_or(named);
    let (drive, rest) = plain.split_once(r":\")?;
    let is_drive = drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic());
    let rest = rest.replace('\\', "/");
    let is_plain = !rest.is_empty() && !rest.split('/').any(|part| matches!(part, "." | ".."));
    let path = drives.join(drive.to_ascii_lowercase());
    (is_drive && is_plain).then(|| path.join(rest))
}
