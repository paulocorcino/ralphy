//! The page that carries the setup link to the browser (ADR-0102 D4): the
//! link holds the setup code, so it goes in an owner-only file the browser
//! opens, never on a command line.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const PAGE_NAME: &str = "setup-link.html";

pub(super) fn path(store: &Path) -> PathBuf {
    store.join(PAGE_NAME)
}

/// Write the page that moves the browser to `link`, over any older page.
pub(super) fn write(store: &Path, link: &str) -> Result<PathBuf> {
    let page = path(store);
    crate::owner_only::create_owner_only_dir(store)?;
    crate::owner_only::write_owner_only(&page, render(link).as_bytes())
        .with_context(|| format!("writing {}", page.display()))?;
    Ok(page)
}

/// Delete the page. A store with no page is not an error.
pub(super) fn delete(store: &Path) -> Result<()> {
    let page = path(store);
    match std::fs::remove_file(&page) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("deleting {}", page.display()))
        }
        _ => Ok(()),
    }
}

fn render(link: &str) -> String {
    format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>Ralphy setup</title>\n\
         <script>location.replace(\"{link}\")</script>\n\
         <p>Opening the Ralphy setup.</p>\n"
    )
}
