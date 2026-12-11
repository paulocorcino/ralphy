//! The setup code in `<store>/setup-code`: 16 random bytes as 32 lowercase hex
//! characters, owner-only from creation. A secret (ADR-0072 D7, ADR-0102 D3):
//! it never reaches a log, an error message or a `Debug` output.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The code that proves the first-run setup is opened by the store's owner.
#[derive(Clone, PartialEq, Eq)]
pub struct SetupCode(String);

impl SetupCode {
    /// The code's text, for the setup link and the owner's own screen only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SetupCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetupCode(..)")
    }
}

fn code_path(store: &Path) -> PathBuf {
    store.join("setup-code")
}

/// Mint a new code and write it owner-only over any older one.
pub(super) fn mint(store: &Path) -> Result<SetupCode> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to mint a setup code");
    let code = SetupCode(crate::lower_hex(&bytes));
    crate::owner_only::create_owner_only_dir(store)?;
    crate::owner_only::write_owner_only(&code_path(store), code.0.as_bytes())?;
    Ok(code)
}

/// The code in the store, or `Ok(None)` when the store has none.
pub(super) fn read(store: &Path) -> Result<Option<SetupCode>> {
    let path = code_path(store);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let text = text.trim();
            Ok((!text.is_empty()).then(|| SetupCode(text.to_owned())))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Whether `candidate` is the code in the store, compared in constant time.
pub(super) fn matches(store: &Path, candidate: &str) -> Result<bool> {
    Ok(
        read(store)?
            .is_some_and(|code| crate::auth::ct_eq(code.0.as_bytes(), candidate.as_bytes())),
    )
}

/// Delete the code. A store with no code is not an error.
pub(super) fn delete(store: &Path) -> Result<()> {
    let path = code_path(store);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("deleting {}", path.display()))
        }
        _ => Ok(()),
    }
}
