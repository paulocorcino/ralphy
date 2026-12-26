//! DPAPI, `CurrentUser` scope: the key belongs to the Windows account on this machine.

#![expect(unsafe_code, reason = "FFI: DPAPI, which protects the store key")]

use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    LocalFree, ERROR_FILE_NOT_FOUND, ERROR_INVALID_DATA, NTE_BAD_KEY_STATE,
};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use zeroize::{Zeroize, Zeroizing};

use super::protocol::Refusal;

/// Names the use of the blob, so a DPAPI blob made for something else does not open here.
/// It is part of every store key on disk: it never changes.
const ENTROPY: &[u8] = b"ralphy store key";
/// The same for the store key of a store in WSL: the key of a Windows store does not open there.
const WSL_ENTROPY: &[u8] = b"ralphy store key of wsl";

pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    protect_as(ENTROPY, plain).map_err(|e| reason_of(&e))
}

pub(super) fn unprotect(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    unprotect_as(ENTROPY, protected).map_err(|e| reason_of(&e))
}

pub(super) fn protect_for_wsl(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    protect_as(WSL_ENTROPY, plain).map_err(|e| refusal_of(&e))
}

pub(super) fn open_for_wsl(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    unprotect_as(WSL_ENTROPY, protected).map_err(|e| refusal_of(&e))
}

fn protect_as(entropy: &[u8], plain: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    let (input, entropy) = (blob_of(plain)?, blob_of(entropy)?);
    let mut output = SystemBuffer::empty();
    // SAFETY: `input` and `entropy` point to live slices that the call only reads; `output` is
    // a valid out pointer, and its buffer is freed by `SystemBuffer`.
    let done = unsafe {
        CryptProtectData(
            &raw const input,
            null(),
            &raw const entropy,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    };
    // The error is read before anything else calls the system.
    let error = io::Error::last_os_error();
    if done == 0 {
        return Err(error);
    }
    output.copy()
}

fn unprotect_as(entropy: &[u8], protected: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    let (input, entropy) = (blob_of(protected)?, blob_of(entropy)?);
    let mut output = SystemBuffer::empty();
    // SAFETY: as in `protect_as`; a null description pointer asks for no description.
    let done = unsafe {
        CryptUnprotectData(
            &raw const input,
            null_mut(),
            &raw const entropy,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output.0,
        )
    };
    let error = io::Error::last_os_error();
    if done == 0 {
        return Err(error);
    }
    output.copy()
}

/// The reason in words, with the text of the system for a code that has none here.
fn reason_of(error: &io::Error) -> String {
    let refusal = refusal_of(error);
    if refusal == Refusal::System {
        error.to_string()
    } else {
        refusal.to_string()
    }
}

fn refusal_of(error: &io::Error) -> Refusal {
    let code = error.raw_os_error().map(i32::cast_unsigned);
    if code == Some(ERROR_INVALID_DATA) {
        Refusal::Damaged
    } else if code == Some(NTE_BAD_KEY_STATE.cast_unsigned()) {
        Refusal::OtherAccount
    } else if code == Some(ERROR_FILE_NOT_FOUND) {
        Refusal::NoKeys
    } else {
        Refusal::System
    }
}

/// A view of `bytes` for an input that DPAPI only reads.
fn blob_of(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(io::Error::other)?,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// The buffer that DPAPI returns: overwritten and freed on every return path.
struct SystemBuffer(CRYPT_INTEGER_BLOB);

impl SystemBuffer {
    fn empty() -> SystemBuffer {
        SystemBuffer(CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        })
    }

    fn bytes(&mut self) -> &mut [u8] {
        let len = usize::try_from(self.0.cbData).unwrap_or(0);
        if self.0.pbData.is_null() {
            return &mut [];
        }
        // SAFETY: a non-null pointer came from DPAPI with `cbData` initialized bytes, and this
        // value is their only owner.
        unsafe { std::slice::from_raw_parts_mut(self.0.pbData, len) }
    }

    fn copy(&mut self) -> io::Result<Zeroizing<Vec<u8>>> {
        let bytes = self.bytes();
        if bytes.is_empty() {
            return Err(io::Error::other("the system returned no bytes"));
        }
        Ok(Zeroizing::new(bytes.to_vec()))
    }
}

impl Drop for SystemBuffer {
    fn drop(&mut self) {
        self.bytes().zeroize();
        // SAFETY: the pointer is null or came from DPAPI, which allocates with LocalAlloc, and
        // it is freed once. A failed free leaks it; there is nothing to report to.
        unsafe { LocalFree(self.0.pbData.cast()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two entropies are in every store key on disk, so their bytes are written here again.
    #[test]
    fn a_store_key_of_an_older_version_opens() {
        const KEY: &[u8] = b"32 bytes that stand for the key.";
        let of_windows = protect_as(b"ralphy store key", KEY).unwrap();
        assert_eq!(unprotect(&of_windows).unwrap().as_slice(), KEY);
        let of_wsl = protect_as(b"ralphy store key of wsl", KEY).unwrap();
        assert_eq!(open_for_wsl(&of_wsl).unwrap().as_slice(), KEY);
    }
}
