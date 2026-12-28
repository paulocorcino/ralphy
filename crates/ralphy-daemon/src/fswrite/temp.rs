//! The temporary file of an atomic write.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes `bytes` to a new file beside `path`. A repo can ship a link under any name, so a name
/// that is there already is an error, never followed.
pub(super) fn write_beside(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let tmp = crate::owner_only::temp_sibling(path).map_err(std::io::Error::other)?;
    let mut file = std::fs::File::create_new(&tmp)?;
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _half_written_removed = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}
