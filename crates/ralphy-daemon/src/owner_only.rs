//! Restrict a store file (token, registry, identity, markers, and the CLI's
//! events and Telegram stores) to the current user: mode `0o600` on unix, and
//! on Windows a protected DACL with one ACE for the current user (ADR-0067:
//! Windows OpenSSH also checks the ACL of a key file). Called on every write,
//! including `desk::save_to` on each drag, so Windows uses the Win32 API
//! in-process rather than spawning `icacls`.
//!
//! Public because the CLI's secret stores share this one implementation
//! (ADR-0072 D7).

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};

/// Write `bytes` to `path` so the file is owner-only from the moment it
/// exists. The bytes go to a sibling temporary file that is created owner-only
/// (mode `0o600` on unix, the owner-only DACL on Windows), then the file is
/// synced and renamed over `path`.
/// Invariant: no temporary file is left behind on any return path.
pub fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<()> {
    write_owner_only_probed(path, bytes, |_| {})
}

/// [`write_owner_only`] for a file its owner may also run: mode `0o700` on
/// unix. Windows has no execute bit: the file gets the same protected DACL.
pub(crate) fn write_owner_only_executable(path: &Path, bytes: &[u8]) -> Result<()> {
    write_with_mode(path, bytes, READ_WRITE_RUN, |_| {})
}

/// The unix mode of an owner-only file, and of one its owner may also run.
const READ_WRITE: u32 = 0o600;
const READ_WRITE_RUN: u32 = 0o700;

/// [`write_owner_only`], with `after_create` called on the temporary file
/// right after it is created, before any byte is written: the test hook that
/// reads its mode at that instant.
fn write_owner_only_probed(
    path: &Path,
    bytes: &[u8],
    after_create: impl FnOnce(&Path),
) -> Result<()> {
    write_with_mode(path, bytes, READ_WRITE, after_create)
}

fn write_with_mode(
    path: &Path,
    bytes: &[u8],
    mode: u32,
    after_create: impl FnOnce(&Path),
) -> Result<()> {
    let tmp = temp_sibling(path)?;
    let file = match create_owner_only_file(&tmp, mode) {
        // A temporary file of a dead process with the same pid: replace it.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            std::fs::remove_file(&tmp)
                .with_context(|| format!("removing the stale {}", tmp.display()))?;
            create_owner_only_file(&tmp, mode)
        }
        other => other,
    }
    .with_context(|| format!("creating {}", tmp.display()))?;
    let written = (|| -> Result<()> {
        let mut file = file;
        after_create(&tmp);
        file.write_all(bytes)
            .with_context(|| format!("writing {}", tmp.display()))?;
        file.sync_all()
            .with_context(|| format!("syncing {}", tmp.display()))?;
        drop(file);
        rename_over(&tmp, path)
            .with_context(|| format!("renaming {} to {}", tmp.display(), path.display()))
    })();
    if let Err(e) = written {
        if let Err(rm) = std::fs::remove_file(&tmp) {
            if rm.kind() != std::io::ErrorKind::NotFound {
                return Err(e.context(format!("also removing {}: {rm}", tmp.display())));
            }
        }
        return Err(e);
    }
    Ok(())
}

/// Renames `from` over `to`, trying again while another process holds `to` open for a moment.
#[cfg(windows)]
pub(crate) fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    // 7 tries, 1.3 s of pauses: 5 tries (0.3 s) failed once under load in the tests (#1278).
    const TRIES: u32 = 7;
    let mut pause = std::time::Duration::from_millis(20);
    let mut tries = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < TRIES && is_brief_lock(&e) => {
                std::thread::sleep(pause);
                pause *= 2;
                tries += 1;
            }
            done => return done,
        }
    }
}

/// Windows refuses a rename with access denied (5) or a sharing violation (32) while an
/// indexer or a scanner holds the file open.
#[cfg(windows)]
fn is_brief_lock(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32))
}

/// Renames `from` over `to`.
#[cfg(not(windows))]
pub(crate) fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

/// A temporary file name beside `path` that no other write of this process uses.
pub(crate) fn temp_sibling(path: &Path) -> Result<std::path::PathBuf> {
    // The counter keeps two writers in one process (the daemon's threads) off
    // each other's temporary file; the pid keeps processes apart.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = path
        .file_name()
        .with_context(|| format!("{} names no file", path.display()))?;
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp_name = name.to_os_string();
    tmp_name.push(format!(".tmp-{}-{n}", std::process::id()));
    Ok(path.with_file_name(tmp_name))
}

/// Append `bytes` to `path` in one write. A file this call creates is
/// owner-only before its first byte, as in [`write_owner_only`]; a file that
/// exists keeps its protection.
pub(crate) fn append_owner_only(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = match create_owner_only_file(path, READ_WRITE) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .with_context(|| format!("opening {}", path.display()))?,
        Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
    };
    file.write_all(bytes)
        .with_context(|| format!("appending to {}", path.display()))
}

/// Create `path` new with the owner-only `mode`.
#[cfg(unix)]
fn create_owner_only_file(path: &Path, mode: u32) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
}

/// Create `path` new with the owner-only DACL already in its security descriptor.
#[cfg(windows)]
fn create_owner_only_file(path: &Path, _mode: u32) -> std::io::Result<std::fs::File> {
    win::create_new(path)
}

/// Create the store directory `path` (and its parents). On unix it gets mode
/// `0o700`; on Windows it keeps the per-user profile's ACL, and each secret
/// file carries its own DACL.
pub fn create_owner_only_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).with_context(|| format!("creating {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("setting owner-only permissions on {}", path.display()))?;
    }
    Ok(())
}

/// Whether `path` is owner-only: mode `0o600` on unix; on Windows a protected
/// DACL whose one ACE gives the current user full access.
#[cfg(unix)]
pub fn is_owner_only(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(meta.permissions().mode() & 0o777 == 0o600)
}

/// Whether `path` is owner-only: mode `0o600` on unix; on Windows a protected
/// DACL whose one ACE gives the current user full access.
#[cfg(windows)]
pub fn is_owner_only(path: &Path) -> Result<bool> {
    let dacl = win::read_dacl(path)?;
    Ok(dacl.protected && dacl.ace_count == 1 && dacl.first_is_user_full_access)
}

/// Restrict `path` to the current user, replacing whatever it inherited.
#[cfg(unix)]
pub(crate) fn set_owner_only(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(path, perms)
        .with_context(|| format!("setting owner-only permissions on {}", path.display()))
}

/// Restrict `path` to the current user, replacing whatever it inherited.
#[cfg(windows)]
pub(crate) fn set_owner_only(path: &Path) -> Result<()> {
    win::protect(path)
        .with_context(|| format!("setting owner-only permissions on {}", path.display()))
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "FFI: the Win32 security API that reads and writes a file's DACL"
)]
pub(crate) mod win {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};

    use anyhow::{bail, Context, Result};
    use windows_sys::Win32::Foundation::{
        CloseHandle, LocalFree, ERROR_SUCCESS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        AddAccessAllowedAce, EqualSid, GetAce, GetLengthSid, GetSecurityDescriptorControl,
        GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
        SetSecurityDescriptorControl, SetSecurityDescriptorDacl, TokenUser, ACCESS_ALLOWED_ACE,
        ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
        TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, CREATE_NEW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// What a file's DACL says, read back from the file system.
    #[derive(Debug, PartialEq)]
    pub(crate) struct Dacl {
        pub(crate) protected: bool,
        pub(crate) ace_count: u16,
        /// The first ACE allows everything to the current user.
        pub(crate) first_is_user_full_access: bool,
    }

    /// Frees the security descriptor `GetNamedSecurityInfoW` allocated, on every
    /// return path.
    struct Descriptor(PSECURITY_DESCRIPTOR);

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: the descriptor came from GetNamedSecurityInfoW and is
            // freed once. A failed free leaks it; there is nothing to report to.
            unsafe { LocalFree(self.0) };
        }
    }

    pub(crate) fn read_dacl(path: &Path) -> Result<Dacl> {
        let wide = wide_path(path);
        let mut dacl: *mut ACL = null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `wide` is NUL-terminated; the out pointers are valid. `sd` is
        // freed by `Descriptor`, and `dacl` points inside it.
        let code = unsafe {
            GetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &raw mut dacl,
                null_mut(),
                &raw mut sd,
            )
        };
        if code != ERROR_SUCCESS {
            let err = io::Error::from_raw_os_error(code.cast_signed());
            bail!("reading the access list of {}: {err}", path.display());
        }
        let sd = Descriptor(sd);

        let mut control = 0u16;
        let mut revision = 0u32;
        // SAFETY: `sd.0` is the descriptor returned above.
        if unsafe { GetSecurityDescriptorControl(sd.0, &raw mut control, &raw mut revision) } == 0 {
            return Err(io::Error::last_os_error()).context("reading the descriptor control");
        }

        let user = CurrentUser::query()?;
        let (ace_count, first_is_user_full_access) = if dacl.is_null() {
            (0, false)
        } else {
            // SAFETY: `dacl` is non-null and points inside `sd`.
            let count = unsafe { (*dacl).AceCount };
            let mut ace: *mut core::ffi::c_void = null_mut();
            // SAFETY: index 0 is checked against `count`; `ace` is a valid out pointer.
            let first = count > 0 && unsafe { GetAce(dacl, 0, &raw mut ace) } != 0 && {
                let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                // SAFETY: GetAce returned a pointer to ACE 0 inside the DACL; an
                // ACCESS_ALLOWED ACE holds its SID from `SidStart` on.
                unsafe {
                    u32::from((*ace).Header.AceType) == ACCESS_ALLOWED_ACE_TYPE
                        && (*ace).Mask == FILE_ALL_ACCESS
                        && EqualSid((&raw const (*ace).SidStart).cast_mut().cast(), user.sid()) != 0
                }
            };
            (count, first)
        };
        Ok(Dacl {
            protected: control & SE_DACL_PROTECTED != 0,
            ace_count,
            first_is_user_full_access,
        })
    }

    /// The `TOKEN_USER` of this process, in a buffer that owns the SID it points
    /// to. `u64` elements keep the buffer aligned for the pointer inside.
    pub(super) struct CurrentUser(Vec<u64>);

    impl CurrentUser {
        pub(super) fn query() -> Result<CurrentUser> {
            let mut raw: HANDLE = null_mut();
            // SAFETY: the pseudo-handle of GetCurrentProcess needs no closing, and
            // `raw` is a valid out pointer for the token handle.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut raw) } == 0 {
                return Err(io::Error::last_os_error()).context("opening the process token");
            }
            let token = Token(raw);

            let mut len = 0u32;
            // SAFETY: a null buffer of length 0 only asks for the size into `len`.
            let probed =
                unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &raw mut len) };
            // The size probe fails by design (ERROR_INSUFFICIENT_BUFFER).
            if probed != 0 || len == 0 {
                return Err(io::Error::last_os_error()).context("sizing the token user");
            }
            let mut buf = vec![0u64; usize::try_from(len).unwrap_or(0).div_ceil(8)];
            // SAFETY: `buf` holds at least `len` writable bytes.
            let filled = unsafe {
                GetTokenInformation(
                    token.0,
                    TokenUser,
                    buf.as_mut_ptr().cast(),
                    len,
                    &raw mut len,
                )
            };
            if filled == 0 {
                return Err(io::Error::last_os_error()).context("reading the token user");
            }
            Ok(CurrentUser(buf))
        }

        /// The user's SID; valid while `self` lives.
        pub(super) fn sid(&self) -> PSID {
            // SAFETY: GetTokenInformation(TokenUser) filled the aligned buffer
            // with a TOKEN_USER whose SID points inside the same buffer.
            unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        }
    }

    /// Closes the token handle on every return path.
    struct Token(HANDLE);

    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: the handle came from OpenProcessToken and is closed once.
            // A failed close leaks one handle; there is nothing to report it to.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// A DACL with one ACE that gives the current user full access, in a
    /// DWORD-aligned buffer, as `InitializeAcl` requires.
    fn owner_acl() -> io::Result<Vec<u32>> {
        let user = CurrentUser::query().map_err(io::Error::other)?;
        let sid = user.sid();
        // SAFETY: `sid` is a valid SID owned by `user`.
        let sid_len = unsafe { GetLengthSid(sid) };
        let sid_len = usize::try_from(sid_len).map_err(io::Error::other)?;
        // The ACE's `SidStart` field is the first 4 bytes of the SID.
        let acl_len =
            size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid_len;
        let mut acl_buf = vec![0u32; acl_len.div_ceil(4)];
        let acl = acl_buf.as_mut_ptr().cast::<ACL>();
        let acl_size = u32::try_from(acl_buf.len() * 4).map_err(io::Error::other)?;
        // SAFETY: `acl` points to `acl_size` writable, DWORD-aligned bytes.
        if unsafe { InitializeAcl(acl, acl_size, ACL_REVISION) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `acl` was initialized above with room for this one ACE, and
        // `sid` stays valid while `user` lives.
        if unsafe { AddAccessAllowedAce(acl, ACL_REVISION, FILE_ALL_ACCESS, sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(acl_buf)
    }

    /// Create `path` new for writing, with a protected owner-only DACL from the
    /// first instant: no handle can be opened under an inherited DACL.
    pub(super) fn create_new(path: &Path) -> io::Result<std::fs::File> {
        use std::os::windows::io::FromRawHandle;
        let mut acl = owner_acl()?;
        // SAFETY: a zeroed SECURITY_DESCRIPTOR is plain data that the call below initializes.
        let mut sd: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
        let psd: PSECURITY_DESCRIPTOR = (&raw mut sd).cast();
        let acl_ptr = acl.as_mut_ptr().cast::<ACL>();
        // SAFETY: `psd` points to a SECURITY_DESCRIPTOR and `acl_ptr` to a valid
        // ACL; both outlive CreateFileW, which copies the descriptor.
        let ready = unsafe {
            InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) != 0
                && SetSecurityDescriptorDacl(psd, 1, acl_ptr, 0) != 0
                && SetSecurityDescriptorControl(psd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) != 0
        };
        if !ready {
            return Err(io::Error::last_os_error());
        }
        let attrs = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
            lpSecurityDescriptor: psd,
            bInheritHandle: 0,
        };
        let wide = wide_path(path);
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        // SAFETY: `wide` is NUL-terminated and `attrs` points to the descriptor
        // above; both outlive the call.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_WRITE,
                share,
                &raw const attrs,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a new, valid file handle that only the File owns.
        Ok(unsafe { std::fs::File::from_raw_handle(handle) })
    }

    fn wide_path(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub(super) fn protect(path: &Path) -> Result<()> {
        let mut acl_buf = owner_acl().context("building the owner-only access list")?;
        let acl = acl_buf.as_mut_ptr().cast::<ACL>();
        let wide = wide_path(path);
        // SAFETY: `wide` is NUL-terminated and `acl` is a valid ACL; both outlive
        // the call. Owner, group and SACL are left unchanged (null).
        let code = unsafe {
            SetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                acl,
                null(),
            )
        };
        if code != ERROR_SUCCESS {
            let err = io::Error::from_raw_os_error(code.cast_signed());
            bail!("writing the file's access list: {err}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod temp_name_tests;

#[cfg(test)]
#[cfg(windows)]
pub(crate) mod tests;

#[cfg(test)]
#[cfg(unix)]
mod unix_tests;
