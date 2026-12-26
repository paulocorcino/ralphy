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

/// Names the use of the blob, so a DPAPI blob made for something else does not open here.
/// It is part of every store key on disk: it never changes.
const ENTROPY: &[u8] = b"ralphy store key";

pub(super) fn protect(plain: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let (input, entropy) = (blob_of(plain)?, blob_of(ENTROPY)?);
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
        return Err(reason_of(&error));
    }
    output.copy()
}

pub(super) fn unprotect(protected: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let (input, entropy) = (blob_of(protected)?, blob_of(ENTROPY)?);
    let mut output = SystemBuffer::empty();
    // SAFETY: as in `protect`; a null description pointer asks for no description.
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
        return Err(reason_of(&error));
    }
    output.copy()
}

/// The code of the system in words, with the text of the system for the others.
fn reason_of(error: &io::Error) -> String {
    let code = error.raw_os_error().map(i32::cast_unsigned);
    if code == Some(ERROR_INVALID_DATA) {
        "the protected bytes are damaged, or were not made for this use".to_owned()
    } else if code == Some(NTE_BAD_KEY_STATE.cast_unsigned()) {
        "it was made by another Windows account or on another computer, or the Windows \
         password was reset"
            .to_owned()
    } else if code == Some(ERROR_FILE_NOT_FOUND) {
        "the keys of the Windows account are not available in this session".to_owned()
    } else {
        error.to_string()
    }
}

/// A view of `bytes` for an input that DPAPI only reads.
fn blob_of(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, String> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(|e| format!("too many bytes: {e}"))?,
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

    fn copy(&mut self) -> Result<Zeroizing<Vec<u8>>, String> {
        let bytes = self.bytes();
        if bytes.is_empty() {
            return Err("the system returned no bytes".to_owned());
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
