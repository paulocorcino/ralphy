//! The user that owns a process, read for the few rows a view shows
//! (ADR-0107 D15). A process the system does not let this user read gives
//! `NotAllowed`, never a guess.

use crate::Known;

/// The name of the user that owns process `pid`. A user with no name in the
/// user database is named by its number.
pub fn of(pid: u32) -> Known<String> {
    native::of(pid)
}

/// `/proc/<pid>/status` (proc(5)).
pub mod linux {
    /// The real uid: the first field of the `Uid:` line. The owner of the
    /// `/proc/<pid>` directory is root for a process that is not dumpable.
    pub fn real_uid(status: &str) -> Option<u32> {
        let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
        line.split_whitespace().next()?.parse().ok()
    }
}

/// The room `getpwuid_r` gets after it said `size` bytes are too few; `None`
/// past 1 MiB, where the uid number names the user.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn grown(size: usize) -> Option<usize> {
    const MOST: usize = 1024 * 1024;
    (size < MOST).then(|| size.saturating_mul(4).min(MOST))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix {
    use std::ffi::CStr;

    /// The name of user `uid` in the user database, or its number.
    pub(super) fn name_of(uid: libc::uid_t) -> String {
        let mut size = 16 * 1024;
        loop {
            match lookup(uid, size) {
                Ok(Some(name)) => return name,
                Err(libc::ERANGE) => match super::grown(size) {
                    Some(more) => size = more,
                    None => return uid.to_string(),
                },
                Ok(None) | Err(_) => return uid.to_string(),
            }
        }
    }

    /// The name of `uid` read with a buffer of `size` bytes, `None` when the
    /// database has no such user, or the error number of `getpwuid_r`.
    #[expect(unsafe_code, reason = "FFI: libc::getpwuid_r")]
    fn lookup(uid: libc::uid_t, size: usize) -> Result<Option<String>, libc::c_int> {
        let mut buffer: Vec<libc::c_char> = vec![0; size];
        // SAFETY: an all-zero `passwd` is a valid value of a plain C struct.
        let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        // SAFETY: every pointer is to live memory of the size passed.
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                &raw mut entry,
                buffer.as_mut_ptr(),
                buffer.len(),
                &raw mut found,
            )
        };
        if status != 0 {
            return Err(status);
        }
        if found.is_null() || entry.pw_name.is_null() {
            return Ok(None);
        }
        // SAFETY: on success `pw_name` points to a NUL-terminated string inside `buffer`.
        let name = unsafe { CStr::from_ptr(entry.pw_name) };
        Ok(Some(name.to_string_lossy().into_owned()))
    }
}

#[cfg(target_os = "linux")]
mod native {
    use crate::{Known, Unknown};

    pub(super) fn of(pid: u32) -> Known<String> {
        match std::fs::read_to_string(format!("/proc/{pid}/status")) {
            Ok(status) => super::linux::real_uid(&status)
                .map(super::unix::name_of)
                .ok_or(Unknown::Failed),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(Unknown::NotAllowed),
            Err(_) => Err(Unknown::Failed),
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use crate::{Known, Unknown};

    /// The short BSD info any user may read, which holds the uid.
    #[expect(unsafe_code, reason = "FFI: proc_pidinfo")]
    pub(super) fn of(pid: u32) -> Known<String> {
        let size =
            libc::c_int::try_from(size_of::<libc::proc_bsdshortinfo>()).or(Err(Unknown::Failed))?;
        let pid = libc::c_int::try_from(pid).or(Err(Unknown::Failed))?;
        // SAFETY: an all-zero `proc_bsdshortinfo` is a valid value of a plain C struct.
        let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a writable struct of `size` bytes, the size passed.
        let written = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDT_SHORTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        if written != size {
            return Err(Unknown::NotAllowed);
        }
        Ok(super::unix::name_of(info.pbsi_uid))
    }
}

#[cfg(windows)]
mod native {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, FALSE, HANDLE,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, LookupAccountSidW, TokenUser, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use crate::{Known, Unknown};

    /// The longest account name Windows gives, in UTF-16 units, with room to spare.
    const NAME_UNITS: usize = 256;

    pub(super) fn of(pid: u32) -> Known<String> {
        let process = Handle::process(pid)?;
        let token = process.token()?;
        let user = token_user(&token)?;
        account_name(&user)
    }

    /// Closes a handle on every return path.
    struct Handle(HANDLE);

    impl Handle {
        #[expect(unsafe_code, reason = "FFI: OpenProcess")]
        fn process(pid: u32) -> Known<Self> {
            // SAFETY: plain call; a null handle is checked below.
            let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
            if raw.is_null() {
                return Err(refused_or_failed());
            }
            Ok(Self(raw))
        }

        #[expect(unsafe_code, reason = "FFI: OpenProcessToken")]
        fn token(&self) -> Known<Self> {
            let mut raw: HANDLE = null_mut();
            // SAFETY: `self.0` is an open process handle; `raw` is a valid out pointer.
            if unsafe { OpenProcessToken(self.0, TOKEN_QUERY, &raw mut raw) } == 0 {
                return Err(refused_or_failed());
            }
            Ok(Self(raw))
        }
    }

    impl Drop for Handle {
        #[expect(unsafe_code, reason = "FFI: CloseHandle")]
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed once. A failed close leaks
            // one handle; there is nothing to report it to.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// `NotAllowed` when the last call was refused, else `Failed`.
    #[expect(unsafe_code, reason = "FFI: GetLastError")]
    fn refused_or_failed() -> Unknown {
        // SAFETY: reads the error of the last call on this thread.
        if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
            Unknown::NotAllowed
        } else {
            Unknown::Failed
        }
    }

    /// The `TOKEN_USER` of `token`, in a buffer that owns the SID it points to.
    /// `u64` elements keep the buffer aligned for the pointer inside.
    #[expect(unsafe_code, reason = "FFI: GetTokenInformation")]
    fn token_user(token: &Handle) -> Known<Vec<u64>> {
        let mut len = 0u32;
        // SAFETY: a null buffer of length 0 only asks for the size into `len`.
        unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &raw mut len) };
        if len == 0 {
            return Err(Unknown::Failed);
        }
        let mut buffer = vec![0u64; usize::try_from(len).unwrap_or(0).div_ceil(8)];
        // SAFETY: `buffer` holds at least `len` writable bytes.
        let filled = unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                len,
                &raw mut len,
            )
        };
        if filled == 0 {
            return Err(Unknown::Failed);
        }
        Ok(buffer)
    }

    /// The account name of the SID in `user`, a buffer `token_user` filled.
    #[expect(unsafe_code, reason = "FFI: LookupAccountSidW")]
    fn account_name(user: &[u64]) -> Known<String> {
        // SAFETY: `token_user` filled the aligned buffer with a TOKEN_USER whose
        // SID points inside the same buffer, which outlives this function.
        let sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut name = [0u16; NAME_UNITS];
        let mut domain = [0u16; NAME_UNITS];
        let mut name_len = u32::try_from(name.len()).unwrap_or(0);
        let mut domain_len = u32::try_from(domain.len()).unwrap_or(0);
        let mut kind: SID_NAME_USE = 0;
        // SAFETY: `sid` is valid (above); each buffer holds its length in UTF-16
        // units and outlives the call.
        let found = unsafe {
            LookupAccountSidW(
                std::ptr::null(),
                sid,
                name.as_mut_ptr(),
                &raw mut name_len,
                domain.as_mut_ptr(),
                &raw mut domain_len,
                &raw mut kind,
            )
        };
        if found == 0 {
            return Err(Unknown::Failed);
        }
        let units = usize::try_from(name_len).unwrap_or(0);
        Ok(String::from_utf16_lossy(name.get(..units).unwrap_or(&name)))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod native {
    use crate::{Known, Unknown};

    pub(super) fn of(_pid: u32) -> Known<String> {
        Err(Unknown::NotSupported)
    }
}

#[cfg(test)]
mod tests {
    use super::grown;
    use super::linux::real_uid;

    #[test]
    fn the_real_uid_is_the_first_field_of_the_uid_line() {
        let status = "Name:\tdaemon\nUmask:\t0022\nPid:\t4242\nPPid:\t1\n\
                      Uid:\t1001\t0\t0\t0\nGid:\t1001\t1001\t1001\t1001\n";
        assert_eq!(real_uid(status), Some(1001));
        assert_eq!(real_uid("Name:\tdaemon\nGid:\t5\t5\t5\t5\n"), None);
    }

    #[test]
    fn a_user_entry_gets_more_room_up_to_one_mebibyte() {
        let sizes: Vec<usize> =
            std::iter::successors(Some(16 * 1024), |size| grown(*size)).collect();
        assert_eq!(sizes, [16 * 1024, 64 * 1024, 256 * 1024, 1024 * 1024]);
    }
}
