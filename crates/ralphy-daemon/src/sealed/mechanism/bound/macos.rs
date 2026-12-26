//! The two values of the machine binding on a Mac, with no root and no session of the desktop.

use super::Machine;

/// The first value: no binding of a Linux system starts with it.
const SYSTEM: &[u8] = b"macos";

/// The Mac with the hardware UUID `hardware`.
pub(super) fn machine_of(hardware: [u8; 16], uid: u32) -> Result<Machine, String> {
    if hardware == [0; 16] {
        return Err("this Mac has no hardware UUID".to_owned());
    }
    Ok(Machine::of(&[SYSTEM, &hardware, &uid.to_le_bytes()]))
}

/// This Mac; the system has the time `limit` to say its UUID.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::gethostuuid and libc::getuid")]
pub(super) fn this_machine(limit: std::time::Duration) -> Result<Machine, String> {
    let mut hardware = [0u8; 16];
    let wait = libc::timespec {
        tv_sec: limit.as_secs().try_into().unwrap_or(libc::time_t::MAX),
        tv_nsec: limit.subsec_nanos().into(),
    };
    // SAFETY: `hardware` has the 16 bytes that the call writes, and `wait` is only read. `getuid`
    // cannot fail, touches no memory and leaves `errno` as it is.
    let (failed, uid) = unsafe {
        let failed = libc::gethostuuid(hardware.as_mut_ptr(), &raw const wait) != 0;
        (failed, libc::getuid())
    };
    if failed {
        let error = std::io::Error::last_os_error();
        return Err(format!(
            "the system does not give its hardware UUID: {error}"
        ));
    }
    machine_of(hardware, uid)
}
