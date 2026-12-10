//! The `git worktree` commands the guard lets run: `list`, and an `add` whose
//! tree is inside the root of the primary, or outside it when the repo turns
//! on `worktree.allow_outside`. A command or a target the guard cannot read is
//! refused.
// ADR-0100 D3, D4.

use std::path::{Component, Path, PathBuf};

use ralphy_core::settings::Settings;
use ralphy_core::Workspace;
use regex::Regex;

use super::wrappers::command_name;
use super::{shell_tokens, GuardContext};

/// The characters that end a segment of a command line, as the guard splits it.
const SEPARATORS: [char; 4] = ['\n', ';', '&', '|'];

/// The characters with which a shell expands a word: a variable, a command,
/// a brace list, a glob.
const EXPANDED: [char; 10] = ['$', '%', '`', '{', '}', '(', ')', '*', '?', '['];

/// Commands that change the directory a later command runs in.
const DIRECTORY_CHANGES: [&str; 6] = [
    "cd",
    "chdir",
    "pushd",
    "set-location",
    "sl",
    "push-location",
];

/// The options of git, before its subcommand, that take the next word as
/// their value.
const VALUE_OPTIONS: [&str; 7] = [
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--super-prefix",
    "--config-env",
    "--attr-source",
];

/// Whether every `git worktree` command in `text` may run: `list`, and an `add`
/// the target rule allows. A segment that `rule` finds and the parser cannot
/// read is refused.
pub(super) fn every_command_is_allowed(text: &str, rule: &Regex, ctx: &GuardContext) -> bool {
    let text = join_continued_lines(text);
    let mut adds = Vec::new();
    for segment in text.split(SEPARATORS).filter(|s| rule.is_match(s)) {
        match read_segment(segment) {
            Some(GitCommand::Harmless) => {}
            Some(GitCommand::Add(add)) => adds.push(add),
            None => return false,
        }
    }
    adds.is_empty() || every_add_is_allowed(&text, &adds, ctx)
}

/// Whether the target of each of `adds` is inside the root of the primary.
fn every_add_is_allowed(text: &str, adds: &[Add], ctx: &GuardContext) -> bool {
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

/// `text` with each line that ends in `\` (a shell) or `` ` `` (PowerShell)
/// joined to the next one.
fn join_continued_lines(text: &str) -> String {
    ["\\\r\n", "\\\n", "`\r\n", "`\n"]
        .iter()
        .fold(text.to_owned(), |out, end| out.replace(end, " "))
}

/// A `git` command of one segment, as the guard reads it.
enum GitCommand {
    /// Not `git worktree`, or `git worktree list`.
    Harmless,
    Add(Add),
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

/// The `git` command of a segment, or `None` for a `git worktree` command
/// other than `list` and `add`, and for a segment the guard cannot read.
fn read_segment(segment: &str) -> Option<GitCommand> {
    if segment.matches('"').count() % 2 == 1 || segment.matches('\'').count() % 2 == 1 {
        return None;
    }
    let tokens = shell_tokens(segment);
    let at = tokens.iter().position(|t| command_name(t) == "git")?;
    let (dirs, rest) = global_options(tokens.get(at + 1..)?)?;
    let [sub, rest @ ..] = rest else {
        return None;
    };
    if !sub.eq_ignore_ascii_case("worktree") {
        return Some(GitCommand::Harmless);
    }
    match rest {
        [verb, ..] if verb == "list" => Some(GitCommand::Harmless),
        [verb, args @ ..] if verb == "add" => Some(GitCommand::Add(Add {
            dirs,
            target: add_target(args)?,
        })),
        _ => None,
    }
}

/// The `-C` folders of git's options before its subcommand, and the words after
/// them. `None` when an option defines an alias, which could name `worktree`.
fn global_options(mut rest: &[String]) -> Option<(Vec<String>, &[String])> {
    let mut dirs = Vec::new();
    loop {
        let first = rest.first()?;
        if !first.starts_with('-') {
            return Some((dirs, rest));
        }
        let width = match read_option(rest)? {
            GitOption::Flag => 1,
            GitOption::Valued(value) => {
                if first == "-C" {
                    dirs.push(value.clone());
                }
                2
            }
        };
        rest = rest.get(width..)?;
    }
}

/// One of git's options before its subcommand.
enum GitOption<'a> {
    Flag,
    /// An option that takes the next word as its value.
    Valued(&'a String),
}

/// The option that starts `words`, or `None` when the words end early or the
/// option sets an alias.
fn read_option(words: &[String]) -> Option<GitOption<'_>> {
    let option = words.first()?.as_str();
    let read = if option == "-C" || VALUE_OPTIONS.contains(&option) {
        GitOption::Valued(words.get(1)?)
    } else {
        GitOption::Flag
    };
    let alias = defines_alias(option) || matches!(read, GitOption::Valued(v) if defines_alias(v));
    (!alias).then_some(read)
}

/// Whether an option or its value sets a git alias (`alias.<name>=…`).
fn defines_alias(word: &str) -> bool {
    word.to_ascii_lowercase().contains("alias.")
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
/// for a path the shell may expand or that climbs above the root. A drive path
/// (`C:/x`) outside Windows is not resolved either.
fn join(base: &Path, written: &str) -> Option<PathBuf> {
    if written.starts_with('~') || written.contains(EXPANDED) || unresolved_drive(written) {
        return None;
    }
    if !cfg!(windows) && written.contains('\\') {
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

/// Whether `written` starts with a drive the guard does not resolve: any drive
/// outside Windows, and a drive with no separator after it (`C:x`).
fn unresolved_drive(written: &str) -> bool {
    let bytes = written.as_bytes();
    let drive = bytes.get(1) == Some(&b':') && bytes.first().is_some_and(u8::is_ascii_alphabetic);
    let rooted = matches!(bytes.get(2), Some(b'/' | b'\\'));
    drive && (!cfg!(windows) || !rooted)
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
