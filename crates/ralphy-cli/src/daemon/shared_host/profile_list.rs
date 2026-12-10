//! FFI: the profiles of `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList`
//! and the accounts that `Winlogon\SpecialAccounts\UserList` hides from the sign-in screen.

use anyhow::{bail, Result};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows_sys::Win32::Security::{LookupAccountSidW, SID_NAME_USE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW, HKEY,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, RRF_RT_REG_BINARY,
};

const PROFILE_LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
const USER_LIST: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList";

struct Key(HKEY);

impl Drop for Key {
    #[expect(unsafe_code, reason = "FFI: RegCloseKey")]
    fn drop(&mut self) {
        // SAFETY: `self.0` is a key that `RegOpenKeyExW` opened, closed once here.
        // A failed close leaves nothing to undo, so its result is not used.
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The key `path` under `HKEY_LOCAL_MACHINE`, or `None` when it does not exist.
#[expect(unsafe_code, reason = "FFI: RegOpenKeyExW")]
fn open(path: &str) -> Result<Option<Key>> {
    let subkey = wide(path);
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
    match status {
        ERROR_SUCCESS => Ok(Some(Key(raw))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => bail!("opening HKEY_LOCAL_MACHINE\\{path} failed (error {status})"),
    }
}

/// Each profile as its SID and its account name. A SID that names no account
/// has an empty name.
pub(super) fn profiles() -> Result<Vec<(String, String)>> {
    let Some(key) = open(PROFILE_LIST)? else {
        bail!("HKEY_LOCAL_MACHINE\\{PROFILE_LIST} does not exist");
    };
    let mut profiles = Vec::new();
    for sid in subkeys(&key)? {
        let account = account_of(&key, &sid).unwrap_or_default();
        profiles.push((sid, account));
    }
    Ok(profiles)
}

#[expect(unsafe_code, reason = "FFI: RegEnumKeyExW")]
fn subkeys(key: &Key) -> Result<Vec<String>> {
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
        names.push(utf16(&name, len));
    }
    Ok(names)
}

fn utf16(buffer: &[u16], len: u32) -> String {
    let used = usize::try_from(len).unwrap_or(0);
    String::from_utf16_lossy(buffer.get(..used).unwrap_or(buffer))
}

/// The account name of the profile `sid`, from its binary `Sid` value.
#[expect(unsafe_code, reason = "FFI: RegGetValueW, LookupAccountSidW")]
fn account_of(key: &Key, sid: &str) -> Option<String> {
    let (subkey, value) = (wide(sid), wide("Sid"));
    // A SID is at most 68 bytes; `u32` units keep its sub-authorities aligned.
    let mut binary = [0u32; 32];
    let mut size = u32::try_from(size_of_val(&binary)).unwrap_or(0);
    // SAFETY: the names are NUL-terminated; `binary` holds `size` bytes; the
    // type out pointer is optional and null.
    let status = unsafe {
        RegGetValueW(
            key.0,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            binary.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let mut name_len = u32::try_from(name.len()).unwrap_or(0);
    let mut domain_len = u32::try_from(domain.len()).unwrap_or(0);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: `binary` holds a SID the registry wrote; each buffer holds its
    // length in UTF-16 units and outlives the call.
    let found = unsafe {
        LookupAccountSidW(
            std::ptr::null(),
            binary.as_mut_ptr().cast(),
            name.as_mut_ptr(),
            &raw mut name_len,
            domain.as_mut_ptr(),
            &raw mut domain_len,
            &raw mut kind,
        )
    };
    (found != 0).then(|| utf16(&name, name_len))
}

/// The DWORD values of the sign-in `UserList`: an account name and its value.
/// A missing list hides nothing.
pub(super) fn hidden_accounts() -> Result<Vec<(String, u32)>> {
    let Some(key) = open(USER_LIST)? else {
        return Ok(Vec::new());
    };
    let mut hidden = Vec::new();
    for index in 0.. {
        match dword_at(&key, index)? {
            Entry::End => break,
            Entry::Other => {}
            Entry::Dword(name, value) => hidden.push((name, value)),
        }
    }
    Ok(hidden)
}

/// One value of a key, as `RegEnumValueW` lists it.
enum Entry {
    End,
    Other,
    Dword(String, u32),
}

#[expect(unsafe_code, reason = "FFI: RegEnumValueW")]
fn dword_at(key: &Key, index: u32) -> Result<Entry> {
    let mut name = [0u16; 256];
    let mut len = u32::try_from(name.len()).unwrap_or(u32::MAX);
    let mut kind = 0u32;
    let mut data = [0u8; 4];
    let mut size = 4u32;
    // SAFETY: `name` holds `len` UTF-16 units and `data` holds `size` bytes;
    // both outlive the call.
    let status = unsafe {
        RegEnumValueW(
            key.0,
            index,
            name.as_mut_ptr(),
            &raw mut len,
            std::ptr::null(),
            &raw mut kind,
            data.as_mut_ptr(),
            &raw mut size,
        )
    };
    match status {
        ERROR_NO_MORE_ITEMS => Ok(Entry::End),
        ERROR_SUCCESS if kind == REG_DWORD && size == 4 => {
            Ok(Entry::Dword(utf16(&name, len), u32::from_le_bytes(data)))
        }
        ERROR_SUCCESS | ERROR_MORE_DATA => Ok(Entry::Other),
        _ => bail!("reading the accounts hidden from the sign-in screen failed (error {status})"),
    }
}
