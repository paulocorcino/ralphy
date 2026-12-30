//! The local fixed volumes of the machine and their free space (ADR-0107 D12):
//! no network, removable, read-only, snap, `squashfs`, `tmpfs` or system
//! volume, and in WSL no drive of Windows. The filter of each system is a pure
//! function, compiled everywhere; only the native list is behind `#[cfg]`.

use crate::{disks, Known};

/// One local fixed volume, in bytes. `free` is the space a normal user may
/// still write, as `df` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    /// The mount point, or the drive (`C:`) on Windows.
    pub mount: String,
    pub total: u64,
    pub free: u64,
    /// The disks it is on, by [`crate::Disk::name`]; empty when the system
    /// does not say.
    pub disks: Vec<String>,
}

/// The local fixed volumes, and those the filter kept whose space the
/// system did not give.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Volumes {
    pub volumes: Vec<Volume>,
    pub unreadable: Vec<String>,
}

impl Volumes {
    /// Adds a volume; `device` is what [`disks::of_volume`] reads its disks from.
    fn push(&mut self, mount: String, device: &str, space: Option<(u64, u64)>) {
        match space {
            Some((total, free)) => self.volumes.push(Volume {
                mount,
                total,
                free,
                disks: disks::of_volume(device),
            }),
            None => self.unreadable.push(mount),
        }
    }
}

/// The local fixed volumes of this machine, read now.
pub fn local() -> Known<Volumes> {
    native::local()
}

/// The bytes a normal user may still write in `folder`, on a volume of any kind; `None` when
/// the system does not say.
pub fn free_at(folder: &std::path::Path) -> Option<u64> {
    native::free_at(folder)
}

/// `/proc/self/mountinfo` (proc(5)).
pub mod linux {
    /// File systems that live on a local disk; every other type (`tmpfs`,
    /// `squashfs`, `nfs`, `9p` of WSL, `fuse.*`, `overlay`) is left out.
    const DISK_FILE_SYSTEMS: [&str; 11] = [
        "ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "f2fs", "jfs", "reiserfs", "bcachefs",
        "nilfs2",
    ];

    /// Where WSL mounts the disks of its other distributions, such as
    /// Docker Desktop's: they belong to another distribution, not to this one.
    const WSL_SHARED: &str = "/mnt/wsl/";

    /// One mounted volume.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Mount<'a> {
        /// The `major:minor` number of its device, or the path of the device when
        /// the number names no device: major 0, which Btrfs and ZFS have.
        pub device: &'a str,
        whole: bool,
        pub mount: String,
    }

    /// The local fixed volumes, one per device: a bind mount or a second
    /// subvolume of a device already listed is left out.
    pub fn local_mounts(mountinfo: &str) -> Vec<Mount<'_>> {
        let mut kept: Vec<Mount<'_>> = Vec::new();
        for entry in mountinfo.lines().filter_map(entry) {
            match kept.iter_mut().find(|seen| seen.device == entry.device) {
                Some(seen) if entry.whole && !seen.whole => *seen = entry,
                Some(_) => {}
                None => kept.push(entry),
            }
        }
        kept
    }

    /// `id parent major:minor root mount options [optional...] - type source super`,
    /// when it is a writable disk file system.
    fn entry(line: &str) -> Option<Mount<'_>> {
        let (left, right) = line.split_once(" - ")?;
        let mut left = left.split(' ').skip(2);
        let (device, root, mount, options) =
            (left.next()?, left.next()?, left.next()?, left.next()?);
        let mut right = right.split(' ');
        let (fs_type, source) = (right.next()?, right.next().unwrap_or(""));
        let super_options = right.next().unwrap_or("");
        let read_only = [options, super_options]
            .iter()
            .any(|options| options.split(',').any(|option| option == "ro"));
        let mount = unescape(mount);
        let local = DISK_FILE_SYSTEMS.contains(&fs_type) && !mount.starts_with(WSL_SHARED);
        let on_path = device.starts_with("0:") && source.starts_with('/');
        (local && !read_only).then_some(Mount {
            device: if on_path { source } else { device },
            whole: root == "/",
            mount,
        })
    }

    /// Undoes the `\ooo` octal escapes of a space, tab, newline and backslash.
    fn unescape(field: &str) -> String {
        let bytes = field.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            let code = bytes
                .get(at + 1..at + 4)
                .filter(|_| byte == b'\\')
                .and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 8).ok());
            out.push(code.unwrap_or(byte));
            at += if code.is_some() { 4 } else { 1 };
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

/// `GetLogicalDriveStringsW`, `GetDriveTypeW` and `GetVolumeInformationW`.
pub mod windows {
    /// `DRIVE_FIXED` of `GetDriveTypeW`.
    pub const DRIVE_FIXED: u32 = 3;
    /// `FILE_READ_ONLY_VOLUME` of the file system flags of `GetVolumeInformationW`.
    pub const FILE_READ_ONLY_VOLUME: u32 = 0x0008_0000;

    /// Whether a drive of this root and type may be a local fixed volume: a
    /// fixed drive with a letter. It is asked before the volume flags, so a
    /// network or removable drive is never touched.
    pub fn keeps_kind(root: &str, kind: u32) -> bool {
        kind == DRIVE_FIXED && letter(root).is_some()
    }

    /// Whether the drive is a local fixed volume: fixed, with a letter, writable.
    pub fn keeps(root: &str, kind: u32, flags: u32) -> bool {
        keeps_kind(root, kind) && flags & FILE_READ_ONLY_VOLUME == 0
    }

    /// The drive of a root such as `C:\`: `C:`.
    pub fn mount(root: &str) -> String {
        letter(root).map_or_else(|| root.to_owned(), |letter| format!("{letter}:"))
    }

    fn letter(root: &str) -> Option<char> {
        let mut chars = root.chars();
        let letter = chars.next().filter(char::is_ascii_alphabetic)?;
        (chars.as_str() == ":\\").then_some(letter)
    }
}

/// The `statfs` records of `getfsstat` (getfsstat(2), `sys/mount.h`).
pub mod macos {
    pub const MNT_RDONLY: u32 = 0x0000_0001;
    pub const MNT_REMOVABLE: u32 = 0x0000_0200;
    pub const MNT_LOCAL: u32 = 0x0000_1000;
    pub const MNT_DONTBROWSE: u32 = 0x0010_0000;

    /// The volume of the user's data. The system hides it from the Finder,
    /// but it holds the free space of the startup disk.
    const DATA_VOLUME: &str = "/System/Volumes/Data";

    /// Whether a mount is a local fixed volume: a local, writable, fixed
    /// APFS or HFS volume the Finder shows, or the data volume. This leaves
    /// out the sealed system volume, `devfs`, `autofs`, network mounts and
    /// the hidden volumes of the startup disk (VM, Preboot, Update).
    pub fn keeps(mount: &str, fs_type: &str, flags: u32) -> bool {
        let disk = flags & MNT_LOCAL != 0 && matches!(fs_type, "apfs" | "hfs");
        let fixed_and_writable = flags & (MNT_RDONLY | MNT_REMOVABLE) == 0;
        let shown = flags & MNT_DONTBROWSE == 0 || mount == DATA_VOLUME;
        disk && fixed_and_writable && shown
    }
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
    };

    use super::{windows, Volumes};
    use crate::{Known, Unknown};

    pub(super) fn local() -> Known<Volumes> {
        let mut volumes = Volumes::default();
        for root in drive_roots()? {
            let wide: Vec<u16> = root.encode_utf16().chain([0]).collect();
            if !windows::keeps_kind(&root, drive_type(&wide)) {
                continue;
            }
            match volume_flags(&wide) {
                Some(flags) if !windows::keeps(&root, windows::DRIVE_FIXED, flags) => {}
                flags => {
                    let mount = windows::mount(&root);
                    let space = flags.and_then(|_| free_space(&wide));
                    volumes.push(mount.clone(), &mount, space);
                }
            }
        }
        Ok(volumes)
    }

    pub(super) fn free_at(folder: &std::path::Path) -> Option<u64> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        free_space(&wide).map(|(_, free)| free)
    }

    /// The roots `C:\`, `D:\`, ... of the drives with a letter.
    #[expect(unsafe_code, reason = "FFI: GetLogicalDriveStringsW")]
    fn drive_roots() -> Known<Vec<String>> {
        // 26 letters of 4 characters (`C:\` and its NUL), and the final NUL.
        let mut buffer = [0u16; 105];
        let size = u32::try_from(buffer.len()).ok().ok_or(Unknown::Failed)?;
        // SAFETY: `buffer` holds `size` writable characters, the size passed.
        let written = unsafe { GetLogicalDriveStringsW(size, buffer.as_mut_ptr()) };
        let written = usize::try_from(written).ok().ok_or(Unknown::Failed)?;
        let text = buffer
            .get(..written)
            .filter(|_| written > 0)
            .ok_or(Unknown::Failed)?;
        Ok(text
            .split(|unit| *unit == 0)
            .filter(|root| !root.is_empty())
            .map(String::from_utf16_lossy)
            .collect())
    }

    #[expect(unsafe_code, reason = "FFI: GetDriveTypeW")]
    fn drive_type(root: &[u16]) -> u32 {
        // SAFETY: `root` is a NUL-terminated wide string.
        unsafe { GetDriveTypeW(root.as_ptr()) }
    }

    #[expect(unsafe_code, reason = "FFI: GetVolumeInformationW")]
    fn volume_flags(root: &[u16]) -> Option<u32> {
        let mut flags = 0u32;
        // SAFETY: `root` is a NUL-terminated wide string; every buffer the call
        // could fill is null with a size of 0, and `flags` is a valid out pointer.
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut flags,
                std::ptr::null_mut(),
                0,
            )
        };
        (ok != 0).then_some(flags)
    }

    /// The total and the free bytes a normal user may write.
    #[expect(unsafe_code, reason = "FFI: GetDiskFreeSpaceExW")]
    fn free_space(root: &[u16]) -> Option<(u64, u64)> {
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: `root` is a NUL-terminated wide string and the two counts are
        // valid out pointers; the third count is optional and null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                root.as_ptr(),
                &raw mut free,
                &raw mut total,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some((total, free))
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::ffi::CString;
    use std::mem::MaybeUninit;

    use super::{linux, Volumes};
    use crate::{Known, Unknown};

    pub(super) fn local() -> Known<Volumes> {
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").or(Err(Unknown::Failed))?;
        let mut volumes = Volumes::default();
        for linux::Mount { device, mount, .. } in linux::local_mounts(&mountinfo) {
            let space = space(&mount);
            volumes.push(mount, device, space);
        }
        Ok(volumes)
    }

    pub(super) fn free_at(folder: &std::path::Path) -> Option<u64> {
        space(folder.to_str()?).map(|(_, free)| free)
    }

    /// The total and the free bytes a normal user may write (`f_bavail`).
    #[expect(unsafe_code, reason = "FFI: statvfs")]
    fn space(mount: &str) -> Option<(u64, u64)> {
        let path = CString::new(mount).ok()?;
        let mut stats = MaybeUninit::<libc::statvfs>::zeroed();
        // SAFETY: `path` is NUL-terminated and `stats` is a valid, writable statvfs.
        if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: the call succeeded, so it wrote the struct, which is only integers.
        let stats = unsafe { stats.assume_init() };
        Some((
            stats.f_blocks.checked_mul(stats.f_frsize)?,
            stats.f_bavail.checked_mul(stats.f_frsize)?,
        ))
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::{macos, Volumes};
    use crate::{Known, Unknown};

    #[expect(unsafe_code, reason = "FFI: statfs")]
    pub(super) fn free_at(folder: &std::path::Path) -> Option<u64> {
        let path = std::ffi::CString::new(folder.to_str()?).ok()?;
        let mut stats = std::mem::MaybeUninit::<libc::statfs>::zeroed();
        // SAFETY: `path` is NUL-terminated and `stats` is a valid, writable statfs.
        if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: the call succeeded, so it wrote the struct, which is only integers.
        let stats = unsafe { stats.assume_init() };
        stats.f_bavail.checked_mul(u64::from(stats.f_bsize))
    }

    /// Room for mounts added between the count and the list.
    const SPARE: usize = 8;

    #[expect(unsafe_code, reason = "FFI: getfsstat")]
    pub(super) fn local() -> Known<Volumes> {
        // SAFETY: a null buffer asks only for the number of mounts.
        let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        let count = usize::try_from(count).ok().ok_or(Unknown::Failed)? + SPARE;
        let mut records: Vec<libc::statfs> = Vec::with_capacity(count);
        let size = count
            .checked_mul(size_of::<libc::statfs>())
            .and_then(|size| i32::try_from(size).ok())
            .ok_or(Unknown::Failed)?;
        // SAFETY: `records` has room for `count` records, `size` bytes, the size passed.
        let written = unsafe { libc::getfsstat(records.as_mut_ptr(), size, libc::MNT_NOWAIT) };
        let written = usize::try_from(written).ok().ok_or(Unknown::Failed)?;
        // SAFETY: the call wrote `written` records, at most `count`.
        unsafe { records.set_len(written.min(count)) };
        let mut volumes = Volumes::default();
        for record in &records {
            let mount = text(&record.f_mntonname);
            if macos::keeps(&mount, &text(&record.f_fstypename), record.f_flags) {
                let block = u64::from(record.f_bsize);
                let space = record
                    .f_blocks
                    .checked_mul(block)
                    .zip(record.f_bavail.checked_mul(block));
                volumes.push(mount, &text(&record.f_mntfromname), space);
            }
        }
        Ok(volumes)
    }

    /// A NUL-terminated C string held in a fixed array.
    fn text(chars: &[libc::c_char]) -> String {
        let bytes: Vec<u8> = chars
            .iter()
            .map(|c| u8::from_ne_bytes(c.to_ne_bytes()))
            .take_while(|byte| *byte != 0)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    use super::Volumes;
    use crate::{Known, Unknown};

    pub(super) fn local() -> Known<Volumes> {
        Err(Unknown::NotSupported)
    }
}

#[cfg(test)]
mod tests;
