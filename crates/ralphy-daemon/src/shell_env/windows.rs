//! Read the user and system variables from the registry, as Explorer builds them.

use std::io;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};

use super::Resolved;

/// A registry hive the environment keys live under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// One registry key: its hive and its path below the hive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryKey {
    pub hive: Hive,
    pub path: String,
}

/// The two keys the environment is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvKeys {
    pub system: RegistryKey,
    pub user: RegistryKey,
}

impl EnvKeys {
    /// The keys Explorer reads at sign-in.
    pub fn explorer() -> Self {
        Self {
            system: RegistryKey {
                hive: Hive::LocalMachine,
                path: r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment".into(),
            },
            user: RegistryKey {
                hive: Hive::CurrentUser,
                path: "Environment".into(),
            },
        }
    }
}

/// Names Windows sets from the logon session, never from the registry: a child keeps the daemon's.
const LOGON_SESSION_NAMES: [&str; 12] = [
    "USERNAME",
    "USERDOMAIN",
    "USERDOMAIN_ROAMINGPROFILE",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "HOMESHARE",
    "LOGONSERVER",
    "APPDATA",
    "LOCALAPPDATA",
    "COMPUTERNAME",
    "SESSIONNAME",
];

fn is_logon_session_name(name: &str) -> bool {
    LOGON_SESSION_NAMES
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name))
}

/// The system variables, then the user ones over them; `Path` is system `;` user.
/// A key that does not exist adds no variable.
pub fn read_registry_env(keys: &EnvKeys) -> io::Result<Resolved> {
    let mut vars = read_key(&keys.system)?;
    for (name, value) in read_key(&keys.user)? {
        merge_user(&mut vars, name, value);
    }
    vars.retain(|(name, _)| !is_logon_session_name(name));
    Ok(Resolved { vars })
}

/// Names are compared without case, as Windows does.
fn merge_user(vars: &mut Vec<(String, String)>, name: String, value: String) {
    let Some(slot) = vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name)) else {
        vars.push((name, value));
        return;
    };
    if name.eq_ignore_ascii_case("Path") && !slot.1.is_empty() {
        slot.1 = format!("{};{value}", slot.1);
    } else {
        slot.1 = value;
    }
}

struct Key(HKEY);

impl Drop for Key {
    #[expect(unsafe_code, reason = "FFI: RegCloseKey")]
    fn drop(&mut self) {
        // SAFETY: `self.0` is a key that `RegOpenKeyExW` opened, closed once here.
        // A failed close leaves nothing to undo, so its result is not used.
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn os_error(status: u32) -> io::Error {
    io::Error::from_raw_os_error(i32::try_from(status).unwrap_or(i32::MAX))
}

#[expect(unsafe_code, reason = "FFI: RegOpenKeyExW")]
fn open(key: &RegistryKey) -> io::Result<Option<Key>> {
    let root = match key.hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    };
    let path = wide(&key.path);
    let mut raw: HKEY = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated and outlives the call; `raw` is a valid out pointer.
    let status = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &raw mut raw) };
    match status {
        ERROR_SUCCESS => Ok(Some(Key(raw))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        other => Err(os_error(other)),
    }
}

/// The text values of one key, `REG_EXPAND_SZ` expanded; other types are skipped.
fn read_key(key: &RegistryKey) -> io::Result<Vec<(String, String)>> {
    let Some(open) = open(key)? else {
        return Ok(Vec::new());
    };
    let (name_len, data_len) = sizes(&open)?;
    let mut vars = Vec::new();
    for index in 0.. {
        match enum_value(&open, index, name_len, data_len)? {
            Entry::Var(name, value) => vars.push((name, value)),
            Entry::NotText => {}
            Entry::End => break,
        }
    }
    Ok(vars)
}

/// The longest value name in UTF-16 units and the largest data in bytes.
#[expect(unsafe_code, reason = "FFI: RegQueryInfoKeyW")]
fn sizes(key: &Key) -> io::Result<(u32, u32)> {
    let (mut name_len, mut data_len) = (0u32, 0u32);
    // SAFETY: every out pointer is null or a live `u32`; the key is open.
    let status = unsafe {
        RegQueryInfoKeyW(
            key.0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut name_len,
            &raw mut data_len,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(os_error(status));
    }
    Ok((name_len + 1, data_len + 2))
}

/// One step of the value enumeration.
enum Entry {
    Var(String, String),
    NotText,
    End,
}

fn units(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

#[expect(unsafe_code, reason = "FFI: RegEnumValueW")]
fn enum_value(key: &Key, index: u32, name_len: u32, data_len: u32) -> io::Result<Entry> {
    let mut name = vec![0u16; units(name_len)];
    let mut data = vec![0u16; units(data_len).div_ceil(2)];
    let mut name_size = name_len;
    let mut data_size = u32::try_from(data.len() * 2).unwrap_or(u32::MAX);
    let mut kind: REG_VALUE_TYPE = 0;
    // SAFETY: `name` holds `name_size` units and `data` holds `data_size` bytes,
    // both live for the call; the key is open.
    let status = unsafe {
        RegEnumValueW(
            key.0,
            index,
            name.as_mut_ptr(),
            &raw mut name_size,
            std::ptr::null(),
            &raw mut kind,
            data.as_mut_ptr().cast(),
            &raw mut data_size,
        )
    };
    match status {
        ERROR_SUCCESS => {}
        ERROR_NO_MORE_ITEMS => return Ok(Entry::End),
        other => return Err(os_error(other)),
    }
    if kind != REG_SZ && kind != REG_EXPAND_SZ {
        return Ok(Entry::NotText);
    }
    name.truncate(units(name_size));
    data.truncate(units(data_size) / 2);
    let value = trim_nuls(&data);
    let value = if kind == REG_EXPAND_SZ {
        expand(value)?
    } else {
        value.to_vec()
    };
    Ok(Entry::Var(
        String::from_utf16_lossy(&name),
        String::from_utf16_lossy(&value),
    ))
}

fn trim_nuls(text: &[u16]) -> &[u16] {
    let end = text.iter().rposition(|&c| c != 0).map_or(0, |i| i + 1);
    text.get(..end).unwrap_or_default()
}

/// Expand `%NAME%` by Windows' own rules: an unknown name stays as text.
#[expect(unsafe_code, reason = "FFI: ExpandEnvironmentStringsW")]
fn expand(text: &[u16]) -> io::Result<Vec<u16>> {
    let source: Vec<u16> = text.iter().copied().chain(std::iter::once(0)).collect();
    let mut out = vec![0u16; source.len().max(64)];
    loop {
        let cap = u32::try_from(out.len()).unwrap_or(u32::MAX);
        // SAFETY: `source` is NUL-terminated; `out` holds `cap` units; both outlive the call.
        let needed = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), out.as_mut_ptr(), cap) };
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        if needed <= cap {
            out.truncate(units(needed));
            return Ok(trim_nuls(&out).to_vec());
        }
        out.resize(units(needed), 0);
    }
}

#[cfg(test)]
mod tests;
