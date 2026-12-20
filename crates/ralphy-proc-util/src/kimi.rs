//! The Kimi Code facts the daemon needs: the home folder Ralphy owns for the
//! consoles, and the hooks in it. Kimi reads hooks only from the `config.toml`
//! of its home, and Ralphy never writes into the operator's own (ADR-0085 D3),
//! so a console gets its own home and its own sign-in (ADR-0085 F6).

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

use crate::hook_form::{hook_for_version, HookCommand, EXEC_FORM_FROM};

/// The variable that names Kimi's home folder.
pub const HOME_ENV: &str = "KIMI_CODE_HOME";

/// The folder of the owned home inside the Ralphy folder.
const OWNED_HOME_DIR: &str = "kimi-home";

/// With this file in its home, Kimi does not offer to import the data of the
/// old `kimi-cli` (0.29.0).
const SKIP_MIGRATION_FILE: &str = ".skip-migration-from-kimi-cli";

/// The arguments of `ralphy` that the hooks run.
const STATUS_HOOK_ARGS: [&str; 3] = ["hook", "status", "kimi"];

/// The seconds Kimi waits for one hook.
const HOOK_TIMEOUT_SECS: i64 = 10;

/// One launch at a time reads and writes the config: a second launch must not
/// read it half written and keep only the hooks.
static PREPARING: Mutex<()> = Mutex::new(());

/// The events the status hook runs on, measured on 0.29.0. `SubagentStart` and
/// `SubagentStop` are left out: they carry no id of the subagent.
const STATUS_EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PermissionResult",
    "Stop",
    "StopFailure",
    "Interrupt",
];

/// The home every Kimi console gets in [`HOME_ENV`]: `kimi-home` in the Ralphy
/// folder (`RALPHY_DAEMON_DIR`, else `~/.ralphy`), as an absolute path.
pub fn owned_home() -> Result<PathBuf> {
    owned_home_with(std::env::var_os("RALPHY_DAEMON_DIR"), crate::home_dir())
}

/// [`owned_home`] over its inputs.
fn owned_home_with(daemon_dir: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf> {
    let ralphy = match daemon_dir {
        Some(dir) => PathBuf::from(dir),
        None => home
            .context("could not find the home folder for the Kimi consoles")?
            .join(".ralphy"),
    };
    let owned = ralphy.join(OWNED_HOME_DIR);
    std::path::absolute(&owned)
        .with_context(|| format!("could not make {} an absolute path", owned.display()))
}

/// Make `home` ready for a console: the status hooks run `exe`, and every
/// other key of its `config.toml` stays, because Kimi keeps the models and the
/// settings of the operator there.
pub fn prepare_home(home: &Path, exe: &Path) -> Result<()> {
    let _one_at_a_time = PREPARING.lock().unwrap_or_else(PoisonError::into_inner);
    std::fs::create_dir_all(home)
        .with_context(|| format!("creating the Kimi folder {}", home.display()))?;
    write_if_changed(&home.join(SKIP_MIGRATION_FILE), "")?;
    let path = home.join("config.toml");
    // A home that Kimi never opened has no config yet.
    let old = match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => read.with_context(|| format!("reading {}", path.display()))?,
    };
    let text = with_hooks(&old, &hook_line(exe)?)
        .with_context(|| format!("reading the Kimi config {}", path.display()))?;
    write_if_changed(&path, &text)
}

/// Whether `home` holds a sign-in. It looks at the names only, never at the
/// content.
pub fn signed_in(home: &Path) -> bool {
    std::fs::read_dir(home.join("credentials")).is_ok_and(|mut files| files.next().is_some())
}

/// The command `ralphy doctor` runs to check the Kimi hook, without a shell.
pub fn check_hook(exe: &Path) -> HookCommand {
    let (major, minor, patch) = EXEC_FORM_FROM;
    let version = format!("{major}.{minor}.{patch}");
    hook_for_version(Some(&version), exe, &STATUS_HOOK_ARGS)
}

/// `config` with the status hooks of `command`. A hook of an earlier Ralphy
/// is replaced; any other hook, key and comment stays as it is.
fn with_hooks(config: &str, command: &str) -> Result<String> {
    let mut doc: DocumentMut = config.parse()?;
    let old = match doc.remove("hooks") {
        None => ArrayOfTables::new(),
        Some(item) => item.into_array_of_tables().map_err(|item| {
            anyhow::anyhow!("`hooks` is {}, not a list of tables", item.type_name())
        })?,
    };
    let mut hooks: ArrayOfTables = old.iter().filter(|h| !is_ours(h)).cloned().collect();
    for event in STATUS_EVENTS {
        hooks.push(status_hook(event, command));
    }
    // The same hooks keep the text as it is, with the comments between them.
    if old.iter().map(hook_key).eq(hooks.iter().map(hook_key)) {
        return Ok(config.to_owned());
    }
    doc.insert("hooks", Item::ArrayOfTables(hooks));
    Ok(doc.to_string())
}

/// What a hook does, whatever its layout in the file.
fn hook_key(hook: &Table) -> (Option<&str>, Option<&str>, Option<i64>) {
    let text = |key: &str| hook.get(key).and_then(Item::as_str);
    (
        text("event"),
        text("command"),
        hook.get("timeout").and_then(Item::as_integer),
    )
}

fn status_hook(event: &str, command: &str) -> Table {
    let mut hook = Table::new();
    hook.insert("event", toml_edit::value(event));
    hook.insert("command", toml_edit::value(command));
    hook.insert("timeout", toml_edit::value(HOOK_TIMEOUT_SECS));
    hook
}

/// A hook Ralphy wrote, whatever program path it names.
fn is_ours(hook: &Table) -> bool {
    hook.get("command")
        .and_then(Item::as_str)
        .is_some_and(|command| command.ends_with(&STATUS_HOOK_ARGS.join(" ")))
}

/// The hook command line. Kimi runs it with `cmd /d /s /c` on Windows and
/// with `sh -c` elsewhere (0.29.0), so the program is in that shell's quotes.
fn hook_line(exe: &Path) -> Result<String> {
    let exe = crate::exe::plain_path(exe.to_path_buf());
    let text = exe
        .to_str()
        .with_context(|| format!("the program path {} is not valid text", exe.display()))?;
    let program = if cfg!(windows) {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    };
    Ok(format!("{program} {}", STATUS_HOOK_ARGS.join(" ")))
}

/// Write `text` to `path` only when the file differs, so a console that is
/// open does not see the file change. The text goes to a file next to it
/// first, so Kimi never reads half a file.
fn write_if_changed(path: &Path, text: &str) -> Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let folder = path.parent().context("the Kimi file has no folder")?;
    let mut next = tempfile::NamedTempFile::new_in(folder)
        .with_context(|| format!("creating a file in {}", folder.display()))?;
    next.write_all(text.as_bytes())
        .with_context(|| format!("writing the next {}", path.display()))?;
    next.persist(path)
        .with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests;
