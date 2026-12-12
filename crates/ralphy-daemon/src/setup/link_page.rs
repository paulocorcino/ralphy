//! The page that carries the setup link to the browser (ADR-0102 D4): the
//! link holds the setup code, so it goes in an owner-only file the browser
//! opens, never on a command line.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

const PAGE_NAME: &str = "setup-link.html";

pub(super) fn path(store: &Path) -> PathBuf {
    store.join(PAGE_NAME)
}

/// Write the page that moves the browser to `link`, over any older page.
/// A link that is not a plain http(s) URL is refused before any file is written.
pub(super) fn write(store: &Path, link: &str) -> Result<PathBuf> {
    check_link(link)?;
    let page = path(store);
    crate::owner_only::create_owner_only_dir(store)?;
    crate::owner_only::write_owner_only(&page, render(link)?.as_bytes())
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

/// A link has the form `<scheme>://<host>:<port>/#setup=<hex>`: only the
/// characters of such a URL may reach the page.
fn check_link(link: &str) -> Result<()> {
    let rest = link
        .strip_prefix("http://")
        .or_else(|| link.strip_prefix("https://"));
    let plain = |c: char| c.is_ascii_alphanumeric() || ".:[]/#=-_".contains(c);
    match rest {
        Some(rest) if !rest.is_empty() && rest.chars().all(plain) => Ok(()),
        _ => bail!("the setup link is not a plain http or https address"),
    }
}

/// The link as a JavaScript string literal that cannot end the script block.
pub(super) fn js_string(link: &str) -> Result<String> {
    let json = serde_json::to_string(link).context("encoding the setup link")?;
    Ok(json.replace('<', "\\u003c"))
}

fn render(link: &str) -> Result<String> {
    Ok(format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>Ralphy setup</title>\n\
         <script>location.replace({})</script>\n\
         <p>Opening the Ralphy setup.</p>\n",
        js_string(link)?
    ))
}
