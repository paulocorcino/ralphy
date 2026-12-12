//! Windows 11 puts a new tray icon in the hidden-icons menu. The shell keeps one
//! entry per icon under `HKCU\Control Panel\NotifyIconSettings`, and
//! `IsPromoted = 1` shows it on the taskbar: the value the shell writes when a
//! user drags the icon there. The value is not documented. The tray writes it
//! only when it is absent, so a user who hides the icon keeps it hidden
//! (ADR-0097 D17).

use std::path::Path;

use anyhow::{ensure, Context, Result};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, REG_DWORD, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

/// The key of the icon entries, under `HKEY_CURRENT_USER`.
pub(crate) const NOTIFY_ICON_SETTINGS: &str = r"Control Panel\NotifyIconSettings";
const EXECUTABLE_PATH: &str = "ExecutablePath";
const IS_PROMOTED: &str = "IsPromoted";
/// The longest name of a registry key, in characters, with its NUL.
const KEY_NAME_MAX: usize = 256;

/// What happened to the icon entry of a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Promotion {
    /// No entry yet: the shell writes it some time after the icon shows.
    NoEntry,
    /// The value was absent and is 1 now.
    Promoted,
    /// The value exists, set by the user or by an earlier run: left as it is.
    AlreadySet(u32),
}

/// Write `IsPromoted = 1` to the entry of `exe` under `HKCU\<root>`, when the
/// entry has no such value. The path is compared without case.
pub(crate) fn promote_under(root: &str, exe: &Path) -> Result<Promotion> {
    let Some(entry) = entry_of(root, exe)? else {
        return Ok(Promotion::NoEntry);
    };
    if let Some(value) = read_dword(&entry, IS_PROMOTED)? {
        return Ok(Promotion::AlreadySet(value));
    }
    write_dword(&entry, IS_PROMOTED, 1)?;
    Ok(Promotion::Promoted)
}

/// The subkey of the entry under `root` whose `ExecutablePath` names `exe`.
fn entry_of(root: &str, exe: &Path) -> Result<Option<String>> {
    let want = exe.to_string_lossy().to_lowercase();
    for name in subkeys(root)? {
        let entry = format!(r"{root}\{name}");
        let path = read_string(&entry, EXECUTABLE_PATH)?;
        if path.is_some_and(|path| path.to_lowercase() == want) {
            return Ok(Some(entry));
        }
    }
    Ok(None)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// An open key, closed on drop.
struct Key(HKEY);

impl Drop for Key {
    #[expect(unsafe_code, reason = "FFI: RegCloseKey")]
    fn drop(&mut self) {
        // SAFETY: a key `RegOpenKeyExW` opened, closed once.
        let code = unsafe { RegCloseKey(self.0) };
        if code != ERROR_SUCCESS {
            tracing::debug!("closing a registry key: error {code}");
        }
    }
}

/// The names of the subkeys of `HKCU\<root>`; none when the key is absent.
#[expect(unsafe_code, reason = "FFI: RegOpenKeyExW and RegEnumKeyExW")]
fn subkeys(root: &str) -> Result<Vec<String>> {
    let root_name = wide(root);
    let mut handle: HKEY = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name and a handle the call writes.
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            root_name.as_ptr(),
            0,
            KEY_READ,
            &raw mut handle,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(Vec::new());
    }
    ensure!(
        code == ERROR_SUCCESS,
        "opening the registry key {root}: error {code}"
    );
    let key = Key(handle);
    let mut names = Vec::new();
    for index in 0u32.. {
        let mut name = [0u16; KEY_NAME_MAX];
        let mut len = u32::try_from(name.len()).context("a key name size")?;
        // SAFETY: `name` holds `len` characters; the other outputs are not asked for.
        let code = unsafe {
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
        if code == ERROR_NO_MORE_ITEMS {
            break;
        }
        ensure!(
            code == ERROR_SUCCESS,
            "listing the registry key {root}: error {code}"
        );
        let len = usize::try_from(len).context("a key name size")?;
        let written = name
            .get(..len)
            .context("a key name longer than its buffer")?;
        names.push(String::from_utf16_lossy(written));
    }
    Ok(names)
}

/// The string `name` of `HKCU\<subkey>`; none when it is absent or not a string.
#[expect(unsafe_code, reason = "FFI: RegGetValueW")]
fn read_string(subkey: &str, name: &str) -> Result<Option<String>> {
    let (key, value) = (wide(subkey), wide(name));
    let mut size = 0u32;
    // SAFETY: NUL-terminated names; a null buffer asks only for the size.
    let first = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut size,
        )
    };
    if first == ERROR_FILE_NOT_FOUND || first == ERROR_UNSUPPORTED_TYPE {
        return Ok(None);
    }
    ensure!(
        first == ERROR_SUCCESS,
        "reading the registry value {name}: error {first}"
    );
    let mut text = vec![0u16; usize::try_from(size).context("a registry value size")? / 2];
    // SAFETY: `text` holds `size` bytes, the size the first call reported.
    let second = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    ensure!(
        second == ERROR_SUCCESS,
        "reading the registry value {name}: error {second}"
    );
    let chars = usize::try_from(size).context("a registry value size")? / 2;
    let written = text
        .get(..chars)
        .context("a registry value longer than its buffer")?;
    let text = String::from_utf16_lossy(written);
    Ok(Some(text.trim_end_matches('\0').to_owned()))
}

/// The number `name` of `HKCU\<subkey>`; none when it is absent.
#[expect(unsafe_code, reason = "FFI: RegGetValueW")]
fn read_dword(subkey: &str, name: &str) -> Result<Option<u32>> {
    let (key, value) = (wide(subkey), wide(name));
    let mut number = 0u32;
    let mut size = 4u32;
    // SAFETY: NUL-terminated names and a buffer of four bytes.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut number).cast(),
            &raw mut size,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    ensure!(
        code == ERROR_SUCCESS,
        "reading the registry value {name}: error {code}"
    );
    Ok(Some(number))
}

#[expect(unsafe_code, reason = "FFI: RegSetKeyValueW")]
fn write_dword(subkey: &str, name: &str, number: u32) -> Result<()> {
    let (key, value) = (wide(subkey), wide(name));
    // SAFETY: NUL-terminated names and a buffer of four bytes.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_DWORD,
            (&raw const number).cast(),
            4,
        )
    };
    ensure!(
        code == ERROR_SUCCESS,
        "writing the registry value {name}: error {code}"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
