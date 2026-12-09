//! Whether this host is a shared host, and the login a shared host requires
//! (ADR-0032 amendment of 2026-11-30, S1 and S4). The answer is computed at
//! install and never stored.

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Result};
use ralphy_daemon::peer::{self, PeerDescriptor};
use ralphy_daemon::{auth, totp, PORT_RANGE};

/// The start refusal of a daemon whose login is required but cannot be met.
pub(super) const NO_AUTHENTICATOR: &str = "this daemon requires a login, but no authenticator \
     is set up: run `ralphy daemon setup`";

/// What `daemon install` learns about the host.
#[derive(Clone, Copy, Debug)]
pub(super) struct HostFacts {
    /// A daemon of another account answers on a port of the range.
    pub(super) neighbor_answers: bool,
    /// The person accounts of the system.
    pub(super) person_accounts: usize,
}

/// A host is shared when a neighbor answers or a second person has an account.
pub(super) fn is_shared(facts: &HostFacts) -> bool {
    facts.neighbor_answers || facts.person_accounts > 1
}

/// The person accounts in `/etc/passwd`: a UID of 1000 or more, not `nobody`
/// (65534), and a shell that lets the account log in.
#[cfg_attr(
    all(not(test), any(windows, target_os = "macos")),
    expect(
        dead_code,
        reason = "the Linux reader calls it; the tests run it on every system"
    )
)]
pub(super) fn person_accounts_in_passwd(text: &str) -> usize {
    text.lines()
        .filter(|line| is_person_in_passwd(line))
        .count()
}

fn is_person_in_passwd(line: &str) -> bool {
    let fields: Vec<&str> = line.split(':').collect();
    let (Some(uid), Some(shell)) = (fields.get(2), fields.get(6)) else {
        return false;
    };
    let Ok(uid) = uid.parse::<u32>() else {
        return false;
    };
    uid >= 1000 && uid != 65534 && !shell.ends_with("nologin") && !shell.ends_with("false")
}

/// The person accounts in the output of `dscl . -list /Users UniqueID`: a UID
/// of 501 or more and a name that does not start with `_`.
#[cfg_attr(
    all(not(test), not(target_os = "macos")),
    expect(
        dead_code,
        reason = "the macOS reader calls it; the tests run it on every system"
    )
)]
pub(super) fn person_accounts_in_dscl(text: &str) -> usize {
    text.lines().filter(|line| is_person_in_dscl(line)).count()
}

fn is_person_in_dscl(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let (Some(name), Some(uid)) = (words.next(), words.next()) else {
        return false;
    };
    let Ok(uid) = uid.parse::<i64>() else {
        return false;
    };
    uid >= 501 && !name.starts_with('_')
}

/// The local user profiles among the subkey `names` of the Windows
/// `ProfileList`: the SIDs that start with `S-1-5-21-`.
#[cfg_attr(
    all(not(test), not(windows)),
    expect(
        dead_code,
        reason = "the Windows reader calls it; the tests run it on every system"
    )
)]
pub(super) fn person_profiles(names: &[String]) -> usize {
    names
        .iter()
        .filter(|name| name.starts_with("S-1-5-21-"))
        .count()
}

/// Whether a daemon answers on a port of the range other than `own_port` and
/// the `own_wsl` ports. Inside WSL the Windows daemon of the same person
/// answers on 127.0.0.1, so there only the person accounts decide.
pub(super) fn neighbor_answers(
    own_port: u16,
    own_wsl: &[u16],
    inside_wsl: bool,
    answers_session: impl Fn(u16) -> bool,
) -> bool {
    !inside_wsl
        && PORT_RANGE
            .clone()
            .filter(|port| *port != own_port && !own_wsl.contains(port))
            .any(answers_session)
}

/// The ports of this person's WSL daemons: the peers with a `nudge` on a
/// loopback address. With mirrored networking they answer on 127.0.0.1.
pub(super) fn own_wsl_ports(peers: &[PeerDescriptor]) -> Vec<u16> {
    peers
        .iter()
        .filter(|p| p.nudge.is_some() && is_loopback(&p.address))
        .map(|p| p.port)
        .collect()
}

fn is_loopback(address: &str) -> bool {
    address == "localhost"
        || address
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The WSL ports of the peers in `store`. A peer that cannot be read is logged
/// and skipped, so install goes on.
fn own_wsl_ports_in(store: &Path) -> Vec<u16> {
    let (peers, rejected) = peer::read_store(&store.join("peers"));
    for reject in &rejected {
        tracing::warn!(?reject, "could not read a peer of this store");
    }
    own_wsl_ports(&peers)
}

/// Whether `GET /api/session` on `port` of this computer answers with JSON
/// that has an `authed` field: that route is public on every policy.
pub(super) fn session_answers(port: u16) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(None)
        .build()
        .into();
    let Ok(mut reply) = agent
        .get(&format!("http://127.0.0.1:{port}/api/session"))
        .call()
    else {
        return false;
    };
    reply
        .body_mut()
        .read_json::<serde_json::Value>()
        .is_ok_and(|body| body.get("authed").is_some())
}

/// The facts of this host, for a daemon of this account on `own_port`.
pub(super) fn host_facts(store: &Path, own_port: u16, answers: impl Fn(u16) -> bool) -> HostFacts {
    let inside_wsl = std::env::var_os("WSL_DISTRO_NAME").is_some();
    let own_wsl = own_wsl_ports_in(store);
    HostFacts {
        neighbor_answers: neighbor_answers(own_port, &own_wsl, inside_wsl, |port| {
            answers(port) && session_answers(port)
        }),
        person_accounts: person_accounts(),
    }
}

/// The person accounts of the system. A count that fails counts one account.
fn person_accounts() -> usize {
    read_person_accounts().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "could not count the person accounts of this computer");
        1
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_person_accounts() -> Result<usize> {
    use anyhow::Context;
    let text = std::fs::read_to_string("/etc/passwd").context("reading /etc/passwd")?;
    Ok(person_accounts_in_passwd(&text))
}

#[cfg(target_os = "macos")]
fn read_person_accounts() -> Result<usize> {
    use anyhow::Context;
    let out = std::process::Command::new("dscl")
        .args([".", "-list", "/Users", "UniqueID"])
        .output()
        .context("running dscl")?;
    if !out.status.success() {
        bail!("dscl failed ({})", out.status);
    }
    Ok(person_accounts_in_dscl(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

#[cfg(windows)]
fn read_person_accounts() -> Result<usize> {
    Ok(person_profiles(&profile_list::subkeys()?))
}

/// Whether the store `dir` holds an armed TOTP seed.
pub(super) fn authenticator_armed(dir: &Path) -> Result<bool> {
    Ok(totp::load_seed_from(&totp::seed_path_in(dir))?.is_some())
}

/// Refuse to start a daemon whose login is required but has no authenticator.
pub(super) fn check_login_ready(dir: &Path) -> Result<()> {
    if auth::require_login_enabled_in(dir) && !authenticator_armed(dir)? {
        bail!(NO_AUTHENTICATOR);
    }
    Ok(())
}

/// FFI: the subkey names of `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList`.
#[cfg(windows)]
mod profile_list {
    use anyhow::{bail, Result};
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    };

    const PROFILE_LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";

    struct Key(HKEY);

    impl Drop for Key {
        #[expect(unsafe_code, reason = "FFI: RegCloseKey")]
        fn drop(&mut self) {
            // SAFETY: `self.0` is a key that `RegOpenKeyExW` opened, closed once here.
            // A failed close leaves nothing to undo, so its result is not used.
            unsafe { RegCloseKey(self.0) };
        }
    }

    #[expect(unsafe_code, reason = "FFI: RegOpenKeyExW")]
    fn open() -> Result<Key> {
        let subkey: Vec<u16> = PROFILE_LIST.encode_utf16().chain(Some(0)).collect();
        let mut raw: HKEY = std::ptr::null_mut();
        // SAFETY: `subkey` is NUL-terminated and outlives the call; `raw` is a
        // valid out pointer.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                0,
                KEY_READ,
                &raw mut raw,
            )
        };
        if status != ERROR_SUCCESS {
            bail!("opening HKEY_LOCAL_MACHINE\\{PROFILE_LIST} failed (error {status})");
        }
        Ok(Key(raw))
    }

    #[expect(unsafe_code, reason = "FFI: RegEnumKeyExW")]
    pub(super) fn subkeys() -> Result<Vec<String>> {
        let key = open()?;
        let mut names = Vec::new();
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = u32::try_from(name.len()).unwrap_or(u32::MAX);
            // SAFETY: `name` holds `len` UTF-16 units and outlives the call; the
            // optional out pointers are null.
            let status = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    name.as_mut_ptr(),
                    &raw mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != ERROR_SUCCESS {
                bail!("reading the profile list failed (error {status})");
            }
            let used = usize::try_from(len).unwrap_or(0);
            names.push(String::from_utf16_lossy(name.get(..used).unwrap_or(&name)));
        }
        Ok(names)
    }
}

#[cfg(test)]
mod tests;
