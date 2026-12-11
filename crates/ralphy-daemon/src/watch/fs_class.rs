//! Whether the disk under a path tells the watcher about changes. A network or
//! WSL drive (9P, SMB, NFS, FUSE) sends no change events, so a repo there is
//! polled from its first watch (issue #1265).

use std::path::Path;

/// Whether a file system reports changes to the OS watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsClass {
    /// The OS watcher hears every change.
    SendsEvents,
    /// The OS watcher hears nothing: a network or WSL drive.
    SendsNone,
}

/// The class of the disk that holds `path`. An answer the code cannot read
/// is [`FsClass::SendsEvents`], so the watcher keeps its native backend.
#[must_use]
pub fn fs_class(path: &Path) -> FsClass {
    platform_class(path)
}

#[cfg(target_os = "linux")]
fn platform_class(path: &Path) -> FsClass {
    match std::fs::read_to_string("/proc/self/mountinfo") {
        Ok(text) => class_from_mountinfo(&text, path),
        Err(e) => {
            tracing::debug!(error = %e, "the mount table could not be read");
            FsClass::SendsEvents
        }
    }
}

#[cfg(target_os = "macos")]
fn platform_class(path: &Path) -> FsClass {
    match macos::fs_type_name(path) {
        Some(name) if macos::sends_none(&name) => FsClass::SendsNone,
        _ => FsClass::SendsEvents,
    }
}

#[cfg(windows)]
fn platform_class(path: &Path) -> FsClass {
    win::class(path)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn platform_class(_path: &Path) -> FsClass {
    FsClass::SendsEvents
}

/// The class from the text of `/proc/self/mountinfo`: the longest mount point
/// that holds `path` decides. No mount point holds it: [`FsClass::SendsEvents`].
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux has a mount table to read")
)]
fn class_from_mountinfo(mountinfo: &str, path: &Path) -> FsClass {
    let deciding = mountinfo
        .lines()
        .filter_map(mount_of_line)
        .filter(|(point, _)| path.starts_with(point))
        .max_by_key(|(point, _)| point.len());
    match deciding {
        Some((_, fstype)) if linux_sends_none(fstype) => FsClass::SendsNone,
        _ => FsClass::SendsEvents,
    }
}

/// The mount point and the file system type of one mountinfo line, or `None`
/// for a line in another shape. Fields: `id parent dev root point opts
/// [optional…] - fstype source superopts`.
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux has a mount table to read")
)]
fn mount_of_line(line: &str) -> Option<(String, &str)> {
    let mut fields = line.split_whitespace();
    let point = fields.nth(4)?;
    let fstype = fields.skip_while(|f| *f != "-").nth(1)?;
    Some((unescape_octal(point), fstype))
}

/// A mountinfo field with its `\NNN` octal escapes (space, tab, newline,
/// backslash) turned back into their bytes.
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux has a mount table to read")
)]
fn unescape_octal(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut rest = field;
    while let Some(at) = rest.find('\\') {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let code = tail.get(1..4).and_then(|d| u8::from_str_radix(d, 8).ok());
        if let Some(byte) = code {
            out.push(char::from(byte));
            rest = tail.get(4..).unwrap_or_default();
        } else {
            out.push('\\');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

/// The Linux file system types that send no inotify event for a change made
/// by another machine: WSL's drvfs (9P), SMB, NFS and FUSE.
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux has a mount table to read")
)]
fn linux_sends_none(fstype: &str) -> bool {
    matches!(
        fstype,
        "9p" | "v9fs" | "cifs" | "smb3" | "nfs" | "nfs4" | "fuse"
    ) || fstype.starts_with("fuse.")
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// The macOS file system types that send no FSEvents for a remote change.
    pub(super) fn sends_none(name: &str) -> bool {
        matches!(
            name,
            "smbfs" | "nfs" | "afpfs" | "webdav" | "macfuse" | "osxfuse"
        )
    }

    /// `statfs`'s `f_fstypename` for `path`, or `None` when it cannot be read.
    #[expect(unsafe_code, reason = "FFI: libc::statfs")]
    pub(super) fn fs_type_name(path: &Path) -> Option<String> {
        let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut st = std::mem::MaybeUninit::<libc::statfs>::zeroed();
        // SAFETY: `c_path` is a NUL-ended string that lives across the call, and
        // `st` is a writable `statfs` the call fills.
        let rc = unsafe { libc::statfs(c_path.as_ptr(), st.as_mut_ptr()) };
        if rc != 0 {
            return None;
        }
        // SAFETY: `statfs` returned 0, so it wrote the whole struct.
        let st = unsafe { st.assume_init() };
        let bytes: Vec<u8> = st
            .f_fstypename
            .iter()
            .map(|c| u8::from_ne_bytes(c.to_ne_bytes()))
            .collect();
        let name = CStr::from_bytes_until_nul(&bytes).ok()?;
        Some(name.to_string_lossy().into_owned())
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Path, Prefix};

    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    use super::FsClass;

    /// `DRIVE_REMOTE` of `GetDriveTypeW` (Win32 `WindowsProgramming`, a
    /// `windows-sys` feature the crate does not turn on).
    const DRIVE_REMOTE: u32 = 4;

    /// A UNC path, or a drive letter Windows maps to a network share.
    pub(super) fn class(path: &Path) -> FsClass {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return FsClass::SendsEvents;
        };
        match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => FsClass::SendsNone,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => drive_class(letter),
            Prefix::Verbatim(_) | Prefix::DeviceNS(_) => FsClass::SendsEvents,
        }
    }

    fn drive_class(letter: u8) -> FsClass {
        if is_remote_drive(letter) {
            FsClass::SendsNone
        } else {
            FsClass::SendsEvents
        }
    }

    #[expect(unsafe_code, reason = "FFI: GetDriveTypeW")]
    fn is_remote_drive(letter: u8) -> bool {
        let root = format!("{}:\\", char::from(letter));
        let wide: Vec<u16> = std::ffi::OsStr::new(&root)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is a NUL-ended UTF-16 string that lives across the call.
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        kind == DRIVE_REMOTE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One mountinfo line that mounts `point` with `fstype`.
    fn line(point: &str, fstype: &str) -> String {
        format!("36 35 98:0 / {point} rw,noatime shared:1 - {fstype} src rw")
    }

    #[test]
    fn a_mount_of_9p_cifs_nfs_or_fuse_sends_no_events() {
        let none = [
            "9p",
            "v9fs",
            "cifs",
            "smb3",
            "nfs",
            "nfs4",
            "fuse",
            "fuse.sshfs",
        ];
        for fstype in none {
            let table = line("/", fstype);
            assert_eq!(
                class_from_mountinfo(&table, Path::new("/repo")),
                FsClass::SendsNone,
                "{fstype}"
            );
        }
        let table = line("/", "ext4");
        assert_eq!(
            class_from_mountinfo(&table, Path::new("/repo")),
            FsClass::SendsEvents
        );
    }

    #[test]
    fn the_longest_mount_point_holding_the_path_decides() {
        let table = format!("{}\n{}\n", line("/", "ext4"), line("/mnt/c", "9p"));
        assert_eq!(
            class_from_mountinfo(&table, Path::new("/mnt/c/Dev/x")),
            FsClass::SendsNone
        );
        assert_eq!(
            class_from_mountinfo(&table, Path::new("/mnt/cx")),
            FsClass::SendsEvents
        );
        assert_eq!(
            class_from_mountinfo("", Path::new("/mnt/c/Dev/x")),
            FsClass::SendsEvents
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_unc_path_sends_no_events_and_a_local_folder_does() {
        assert_eq!(fs_class(Path::new(r"\\server\share\x")), FsClass::SendsNone);
        assert_eq!(
            fs_class(Path::new(r"\\?\UNC\server\share\x")),
            FsClass::SendsNone
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let local = std::fs::canonicalize(dir.path()).expect("canonical");
        assert_eq!(fs_class(&local), FsClass::SendsEvents);
    }

    #[test]
    fn a_mount_point_with_a_space_is_read_back_whole() {
        let table = format!(
            "{}\n{}\n",
            line("/", "ext4"),
            line("/mnt/my\\040share", "cifs")
        );
        assert_eq!(
            class_from_mountinfo(&table, Path::new("/mnt/my share/x")),
            FsClass::SendsNone
        );
    }
}
