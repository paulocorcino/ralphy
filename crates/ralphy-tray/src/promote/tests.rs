//! The promotion under a scratch key of HKCU with fake icon entries, never
//! the real `Control Panel\NotifyIconSettings` of the person running the tests.

use std::path::Path;

use windows_sys::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, REG_SZ};

use super::*;

const RALPHY: &str = r"C:\Users\someone\AppData\Local\Programs\Ralphy\ralphy.exe";

/// A key under `HKCU\Software` that exists only for one test, removed on drop.
struct ScratchKey(String);

impl ScratchKey {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or_default(|d| d.as_nanos());
        ScratchKey(format!(
            r"Software\Ralphy-test-{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn entry(&self, name: &str) -> String {
        format!(r"{}\{name}", self.0)
    }

    /// A fake icon entry `name` for `exe`, with `IsPromoted` when given.
    fn add_entry(&self, name: &str, exe: &str, promoted: Option<u32>) {
        let entry = self.entry(name);
        let path: Vec<u8> = wide(exe).iter().flat_map(|c| c.to_le_bytes()).collect();
        set(&entry, EXECUTABLE_PATH, REG_SZ, &path);
        if let Some(value) = promoted {
            set(&entry, IS_PROMOTED, REG_DWORD, &value.to_le_bytes());
        }
    }

    fn promoted(&self, name: &str) -> Option<u32> {
        read_dword(&self.entry(name), IS_PROMOTED).expect("reading IsPromoted")
    }
}

#[expect(unsafe_code, reason = "FFI: RegSetKeyValueW")]
fn set(subkey: &str, name: &str, kind: u32, bytes: &[u8]) {
    let (key, value) = (wide(subkey), wide(name));
    let len = u32::try_from(bytes.len()).expect("a small test value");
    // SAFETY: NUL-terminated names and a buffer of `len` bytes.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            kind,
            bytes.as_ptr().cast(),
            len,
        )
    };
    assert_eq!(code, ERROR_SUCCESS, "writing the scratch value");
}

impl Drop for ScratchKey {
    #[expect(unsafe_code, reason = "FFI: RegDeleteTreeW")]
    fn drop(&mut self) {
        let key = wide(&self.0);
        // SAFETY: a NUL-terminated name of a key this test created.
        let _code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
    }
}

fn promote(key: &ScratchKey, exe: &str) -> Promotion {
    promote_under(&key.0, Path::new(exe)).expect("promoting")
}

#[test]
fn an_entry_with_no_value_is_promoted() {
    let key = ScratchKey::new("promote-absent");
    key.add_entry("1", r"C:\Windows\explorer.exe", Some(0));
    key.add_entry("2", RALPHY, None);
    assert_eq!(promote(&key, RALPHY), Promotion::Promoted);
    assert_eq!(key.promoted("2"), Some(1));
}

#[test]
fn a_value_the_user_set_is_left() {
    let key = ScratchKey::new("promote-user");
    key.add_entry("1", RALPHY, Some(0));
    assert_eq!(promote(&key, RALPHY), Promotion::AlreadySet(0));
    assert_eq!(key.promoted("1"), Some(0));
}

#[test]
fn an_entry_for_another_program_is_not_touched() {
    let key = ScratchKey::new("promote-other");
    key.add_entry("1", r"C:\Program Files\Other\other.exe", None);
    assert_eq!(promote(&key, RALPHY), Promotion::NoEntry);
    assert_eq!(key.promoted("1"), None);
}

#[test]
fn the_path_is_compared_without_case() {
    let key = ScratchKey::new("promote-case");
    key.add_entry("1", &RALPHY.to_uppercase(), None);
    assert_eq!(promote(&key, RALPHY), Promotion::Promoted);
    assert_eq!(key.promoted("1"), Some(1));
}
