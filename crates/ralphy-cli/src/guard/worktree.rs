//! The target rule of `git worktree add`: a tree inside the root of the
//! primary is allowed; a tree outside it only when the repo turns on
//! `worktree.allow_outside`. A target the guard cannot resolve is outside.
// ADR-0100 D3, D4.

use std::path::{Component, Path, PathBuf};

use ralphy_core::settings::Settings;
use ralphy_core::Workspace;
use regex::Regex;

use super::wrappers::command_name;
use super::{shell_tokens, GuardContext};

/// The characters that end a segment of a command line, as the guard splits it.
const SEPARATORS: [char; 4] = ['\n', ';', '&', '|'];

/// Commands that change the directory a later command runs in.
const DIRECTORY_CHANGES: [&str; 6] = [
    "cd",
    "chdir",
    "pushd",
    "set-location",
    "sl",
    "push-location",
];

/// Whether every `git worktree` command that `rule` finds in `text` is an
/// `add` the target rule allows. The `worktree` group of `rule` captures the
/// subcommand.
pub(super) fn every_add_is_allowed(text: &str, rule: &Regex, ctx: &GuardContext) -> bool {
    let subcommands: Vec<&str> = rule
        .captures_iter(text)
        .filter_map(|c| c.name("worktree").map(|m| m.as_str()))
        .collect();
    if subcommands.is_empty() || subcommands.iter().any(|s| !s.eq_ignore_ascii_case("add")) {
        return false;
    }
    let adds: Vec<Add> = text
        .split(SEPARATORS)
        .filter_map(|segment| parse_add(&shell_tokens(segment)))
        .collect();
    // A match the parser cannot read (a script in quotes) is not judged.
    if adds.len() != subcommands.len() {
        return false;
    }
    let Some(root) = Root::of(Path::new(&ctx.cwd)) else {
        return false;
    };
    if root.allow_outside {
        return true;
    }
    // After `cd`, a relative target no longer resolves against the session's folder.
    !changes_directory(text)
        && adds
            .iter()
            .all(|add| add.path(&ctx.cwd).is_some_and(|p| root.holds(&p)))
}

/// One `git [-C <dir>]… worktree add [<options>] <path>` command.
struct Add {
    /// The `-C` folders, in order: each resolves against the one before.
    dirs: Vec<String>,
    target: String,
}

impl Add {
    /// The target as an absolute path, or `None` when it cannot be resolved.
    fn path(&self, cwd: &str) -> Option<PathBuf> {
        let mut base = PathBuf::from(cwd);
        for dir in &self.dirs {
            base = join(&base, dir)?;
        }
        join(&base, &self.target)
    }
}

/// The `git worktree add` command in a segment's tokens, if there is one.
fn parse_add(tokens: &[String]) -> Option<Add> {
    let at = tokens.iter().position(|t| command_name(t) == "git")?;
    let (dirs, rest) = global_options(tokens.get(at + 1..)?)?;
    let [sub, verb, args @ ..] = rest else {
        return None;
    };
    if sub != "worktree" || verb != "add" {
        return None;
    }
    Some(Add {
        dirs,
        target: add_target(args)?,
    })
}

/// The `-C` folders of git's options before its subcommand, and the words after them.
fn global_options(mut rest: &[String]) -> Option<(Vec<String>, &[String])> {
    let mut dirs = Vec::new();
    loop {
        let first = rest.first()?.as_str();
        match first {
            "-C" => {
                dirs.push(rest.get(1)?.clone());
                rest = rest.get(2..)?;
            }
            "-c" => rest = rest.get(2..)?,
            _ if first.starts_with('-') => rest = rest.get(1..)?,
            _ => return Some((dirs, rest)),
        }
    }
}

/// The `<path>` of `git worktree add [<options>] <path> [<commit>]`.
fn add_target(args: &[String]) -> Option<String> {
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        if arg == "--" {
            return args.get(at + 1).cloned();
        }
        if !arg.starts_with('-') {
            return Some(arg.clone());
        }
        at += 1 + usize::from(takes_value(arg));
    }
    None
}

/// Whether the option `flag` of `git worktree add` takes the next word as its
/// value: `--reason`, and `-b` or `-B` at the end of a cluster (`-fb <name>`).
fn takes_value(flag: &str) -> bool {
    if let Some(long) = flag.strip_prefix("--") {
        return long == "reason";
    }
    flag.find(['b', 'B']).is_some_and(|at| at + 1 == flag.len())
}

/// `written` resolved against `base`, with `.` and `..` folded, or `None`
/// for a path that names a variable or the home folder, or that climbs above
/// the root. A drive path (`C:/x`) outside Windows is not resolved either.
fn join(base: &Path, written: &str) -> Option<PathBuf> {
    if written.starts_with('~') || written.contains(['$', '%', '`']) {
        return None;
    }
    let bytes = written.as_bytes();
    let drive = bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic);
    if drive && !cfg!(windows) {
        return None;
    }
    let mut out = PathBuf::new();
    for part in base.join(written).components() {
        match part {
            Component::ParentDir if !out.pop() => return None,
            Component::ParentDir | Component::CurDir => {}
            other @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => {
                out.push(other);
            }
        }
    }
    Some(out)
}

/// Whether a segment of `text` changes the directory.
fn changes_directory(text: &str) -> bool {
    text.split(SEPARATORS).any(|segment| {
        shell_tokens(segment)
            .first()
            .is_some_and(|word| DIRECTORY_CHANGES.contains(&command_name(word).as_str()))
    })
}

/// The root of the primary and its setting.
struct Root {
    /// Canonical, so a link or a short name in a path does not hide where it is.
    path: PathBuf,
    allow_outside: bool,
}

impl Root {
    /// The root of the primary of the repository at `cwd`. `None` when git
    /// cannot name it, and every `add` is then denied.
    fn of(cwd: &Path) -> Option<Root> {
        let Ok(primary) = ralphy_core::checkouts::primary(cwd) else {
            return None;
        };
        // A settings file that cannot be read leaves the setting off.
        let allow_outside = Settings::load(&Workspace::new(&primary))
            .is_ok_and(|settings| settings.worktree.allow_outside());
        let path = std::fs::canonicalize(&primary).unwrap_or(primary);
        Some(Root {
            path,
            allow_outside,
        })
    }

    /// Whether `target` is strictly inside the root.
    fn holds(&self, target: &Path) -> bool {
        let target = real(target);
        target != self.path && target.starts_with(&self.path)
    }
}

/// `path` with its longest existing ancestor made canonical; the folders that
/// do not exist yet follow as written.
fn real(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        if let Ok(canonical) = std::fs::canonicalize(existing) {
            return missing
                .iter()
                .rev()
                .fold(canonical, |out, name| out.join(name));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}
