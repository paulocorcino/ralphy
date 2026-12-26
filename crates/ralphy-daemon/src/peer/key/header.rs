//! What an OpenSSH private key file says in clear: whether it is encrypted, and
//! its public half (the format is `PROTOCOL.key` of OpenSSH).

use anyhow::{Context, Result};
use data_encoding::BASE64;
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"openssh-key-v1\0";

/// The part of a private key file that needs no passphrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHeader {
    /// Whether the key opens only with a passphrase.
    pub encrypted: bool,
    /// The base64 body of the public half, as a public key line has it.
    pub public_body: String,
}

impl KeyHeader {
    /// The public key line of this key, for a key whose public file is gone.
    pub(super) fn public_line(&self) -> String {
        public_line(&self.public_body)
    }
}

/// The public key line of the peer key with the base64 body `body`.
pub(super) fn public_line(body: &str) -> String {
    format!("ssh-ed25519 {body} ralphy-peer")
}

/// The header of the private key `file`. It fails for any other kind of file.
pub fn read_header(file: &[u8]) -> Result<KeyHeader> {
    header(file).context("this is not an OpenSSH private key")
}

fn header(file: &[u8]) -> Option<KeyHeader> {
    let bytes = body(file)?;
    let mut rest = bytes.strip_prefix(MAGIC)?;
    let cipher = take_string(&mut rest)?;
    let _kdf = take_string(&mut rest)?;
    let _kdf_options = take_string(&mut rest)?;
    if take_length(&mut rest)? != 1 {
        return None;
    }
    let public = take_string(&mut rest)?;
    Some(KeyHeader {
        encrypted: cipher != b"none",
        public_body: BASE64.encode(public),
    })
}

/// The bytes between the first and the last line. A key with no passphrase is
/// in clear there.
fn body(file: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let text = std::str::from_utf8(file).ok()?.trim();
    let inside = text
        .strip_prefix("-----BEGIN OPENSSH PRIVATE KEY-----")?
        .strip_suffix("-----END OPENSSH PRIVATE KEY-----")?;
    let mut base64 = Zeroizing::new(String::with_capacity(inside.len()));
    base64.extend(inside.split_ascii_whitespace());
    BASE64.decode(base64.as_bytes()).ok().map(Zeroizing::new)
}

fn take_length(rest: &mut &[u8]) -> Option<usize> {
    let (length, after) = rest.split_first_chunk::<4>()?;
    *rest = after;
    usize::try_from(u32::from_be_bytes(*length)).ok()
}

fn take_string<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = take_length(rest)?;
    let (string, after) = rest.split_at_checked(length)?;
    *rest = after;
    Some(string)
}
