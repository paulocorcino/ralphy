//! The `q` strings of Drive's `files.list`, with every name quoted.

/// The MIME type Drive gives a folder.
pub(crate) const FOLDER: &str = "application/vnd.google-apps.folder";

/// What a named child must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Folder,
    File,
}

/// A string literal of the query language: `\` and `'` are escaped with `\`.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Every child of `parent` that is not in the trash.
pub(crate) fn children(parent: &str) -> String {
    format!("{} in parents and trashed = false", quoted(parent))
}

/// The children of `parent` named `name` that are of `kind`.
pub(crate) fn named(parent: &str, name: &str, kind: Kind) -> String {
    let operator = match kind {
        Kind::Folder => "=",
        Kind::File => "!=",
    };
    format!(
        "name = {} and mimeType {operator} {} and {}",
        quoted(name),
        quoted(FOLDER),
        children(parent)
    )
}
