use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};

use super::{read_registry_env, EnvKeys, Hive, RegistryKey, LOGON_SESSION_NAMES};

/// A scratch key `HKCU\Software\RalphyTest\<pid>\<test>`, deleted on drop.
struct Scratch {
    root: String,
}

impl Scratch {
    fn new(test: &str) -> Self {
        let root = format!("Software\\RalphyTest\\{}\\{test}", std::process::id());
        Self { root }
    }

    fn key(&self, leaf: &str) -> RegistryKey {
        RegistryKey {
            hive: Hive::CurrentUser,
            path: format!("{}\\{leaf}", self.root),
        }
    }

    fn keys(&self) -> EnvKeys {
        EnvKeys {
            system: self.key("system"),
            user: self.key("user"),
        }
    }

    #[expect(unsafe_code, reason = "FFI: write a test value under the scratch key")]
    fn set(&self, leaf: &str, name: &str, kind: REG_VALUE_TYPE, value: &str) {
        let path = wide(&format!("{}\\{leaf}", self.root));
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is NUL-terminated; `key` is a valid out pointer.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &raw mut key,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "create the scratch key");
        let name = wide(name);
        let data = wide(value);
        let size = u32::try_from(data.len() * 2).expect("a test value is short");
        // SAFETY: `key` is open; `name` and `data` are NUL-terminated and outlive the calls.
        let status =
            unsafe { RegSetValueExW(key, name.as_ptr(), 0, kind, data.as_ptr().cast(), size) };
        // SAFETY: `key` was opened above and is closed once.
        unsafe { RegCloseKey(key) };
        assert_eq!(status, ERROR_SUCCESS, "set the scratch value");
    }
}

impl Drop for Scratch {
    #[expect(unsafe_code, reason = "FFI: delete the scratch key")]
    fn drop(&mut self) {
        let path = wide(&self.root);
        // SAFETY: `path` is NUL-terminated and outlives the call.
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) };
        assert_eq!(status, ERROR_SUCCESS, "delete the scratch key");
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn value_of(vars: &[(String, String)], name: &str) -> Option<String> {
    vars.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
}

#[test]
fn a_user_variable_reaches_the_resolved_env() {
    let scratch = Scratch::new("user_variable");
    scratch.set("system", "RALPHY_SYS_ONLY", REG_SZ, "sys");
    scratch.set("user", "RALPHY_USER_VAR", REG_SZ, "hello world");
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    assert_eq!(
        value_of(&got.vars, "RALPHY_USER_VAR").as_deref(),
        Some("hello world")
    );
    assert_eq!(
        value_of(&got.vars, "RALPHY_SYS_ONLY").as_deref(),
        Some("sys")
    );
}

#[test]
fn an_expand_value_is_expanded() {
    let scratch = Scratch::new("expand_value");
    scratch.set("system", "RALPHY_SYS_ONLY", REG_SZ, "sys");
    scratch.set("user", "RALPHY_EXPAND", REG_EXPAND_SZ, "%SystemRoot%\\x");
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    let root = std::env::var("SystemRoot").expect("Windows sets SystemRoot");
    assert_eq!(
        value_of(&got.vars, "RALPHY_EXPAND"),
        Some(format!("{root}\\x"))
    );
}

#[test]
fn path_joins_the_system_and_user_values() {
    let scratch = Scratch::new("path_join");
    scratch.set("system", "Path", REG_SZ, "C:\\sys1;C:\\sys2");
    scratch.set("user", "Path", REG_SZ, "C:\\user1");
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    let paths: Vec<_> = got
        .vars
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("Path"))
        .collect();
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert_eq!(paths[0].1, "C:\\sys1;C:\\sys2;C:\\user1");
}

#[test]
fn a_logon_session_name_is_not_taken_from_the_registry() {
    let scratch = Scratch::new("logon_names");
    scratch.set("system", "USERNAME", REG_SZ, "SYSTEM");
    scratch.set("user", "username", REG_SZ, "someone");
    scratch.set("user", "RALPHY_USER_VAR", REG_SZ, "kept");
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    assert!(
        !got.vars
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("USERNAME")),
        "{:?}",
        got.vars
    );
    assert_eq!(
        value_of(&got.vars, "RALPHY_USER_VAR").as_deref(),
        Some("kept")
    );
}

fn has_name(vars: &[(String, String)], name: &str) -> bool {
    vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
}

#[test]
fn a_logon_session_name_only_in_the_user_key_is_dropped_in_any_case() {
    let scratch = Scratch::new("logon_name_case");
    scratch.set("user", "Username", REG_SZ, "someone");
    scratch.set("user", "RALPHY_USER_VAR", REG_SZ, "kept");
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    assert!(!has_name(&got.vars, "USERNAME"), "{:?}", got.vars);
    assert_eq!(
        value_of(&got.vars, "RALPHY_USER_VAR").as_deref(),
        Some("kept")
    );
}

#[test]
fn every_logon_session_name_in_the_user_key_is_dropped() {
    let names = [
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
    let scratch = Scratch::new("logon_name_table");
    for name in names {
        scratch.set("user", name, REG_SZ, "from the registry");
    }
    let got = read_registry_env(&scratch.keys()).expect("read the scratch keys");
    let kept: Vec<_> = names.iter().filter(|n| has_name(&got.vars, n)).collect();
    assert!(kept.is_empty(), "taken from the registry: {kept:?}");
    assert_eq!(
        names.len(),
        LOGON_SESSION_NAMES.len(),
        "a new name is tested here too"
    );
}
