//! The `git worktree` commands the guard lets run: `list` and `prune`; an
//! `add` or a `move` whose target is inside the root of the primary, or
//! outside it when the repo turns on `worktree.allow_outside`; a `remove`
//! with no `--force` of a tree that holds no directory link. A command or a
//! target the guard cannot read is refused.
// ADR-0100 D3, D4 (amended 2026-12-12).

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

/// Why a `git worktree` command may not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// A verb the guard does not let run, or a command it cannot read.
    Command,
    /// A folder that the text of the command does not settle.
    Folder,
    Outside,
    /// A removal that is forced, or of a tree that git may not remove safely.
    Remove,
}

impl Refusal {
    /// The reason an agent reads: it says what to do instead.
    pub(super) fn reason(self) -> &'static str {
        match self {
            Refusal::Command => {
                "this git worktree command cannot be judged; \
                 use git worktree list, add, move, remove or prune, written directly"
            }
            Refusal::Folder => {
                "the folder of a git worktree command cannot be read; \
                 write the full path of the worktree, with no variable or wildcard"
            }
            Refusal::Outside => {
                "a worktree outside the project folder is blocked; create or move it \
                 inside the project (for example .claude/worktrees/<name>)"
            }
            Refusal::Remove => {
                "removing a worktree with --force, or one that holds a linked folder, \
                 is left to Ralphy; if its folder is already gone, run git worktree prune"
            }
        }
    }
}

/// Judge every `git worktree` command in `text`: the first one that may not
/// run refuses it all. `rule` finds the segments.
pub(super) fn judge(text: &str, rule: &Regex, ctx: &GuardContext) -> Result<(), Refusal> {
    let text = join_continued_lines(text);
    let mut placed = Vec::new();
    let mut removed = Vec::new();
    for segment in text.split(SEPARATORS).filter(|s| rule.is_match(s)) {
        match read_segment(segment) {
            Some(GitCommand::Harmless) => {}
            Some(GitCommand::Place(target)) => placed.push(target),
            Some(GitCommand::Remove(remove)) => removed.push(remove),
            None => return Err(Refusal::Command),
        }
    }
    // After `cd`, a relative target no longer resolves against the session's folder.
    let moved = changes_directory(&text);
    let mut targets = placed.iter().chain(removed.iter().map(|r| &r.tree));
    if moved && targets.any(|target| !target.is_absolute()) {
        return Err(Refusal::Folder);
    }
    for remove in &removed {
        remove.judge(&ctx.cwd)?;
    }
    judge_places(&placed, ctx)
}

/// Refuse a target of `placed` that is not inside the root of the primary.
fn judge_places(placed: &[Target], ctx: &GuardContext) -> Result<(), Refusal> {
    if placed.is_empty() {
        return Ok(());
    }
    let root = Root::of(Path::new(&ctx.cwd)).ok_or(Refusal::Outside)?;
    if root.allow_outside {
        return Ok(());
    }
    for target in placed {
        let path = target.path(&ctx.cwd).ok_or(Refusal::Folder)?;
        if !root.holds(&path) {
            return Err(Refusal::Outside);
        }
    }
    Ok(())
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
    /// Not `git worktree`, or `git worktree list` or `prune`.
    Harmless,
    /// `add` or `move`: the folder the tree goes to.
    Place(Target),
    Remove(Remove),
}

/// The path a `git [-C <dir>]… worktree <verb>` command names.
struct Target {
    /// The `-C` folders, in order: each resolves against the one before.
    dirs: Vec<String>,
    written: String,
}

impl Target {
    /// Whether the target names one folder wherever the command runs.
    fn is_absolute(&self) -> bool {
        let mut words = self.dirs.iter().chain([&self.written]);
        words.any(|word| Path::new(word).is_absolute())
    }

    /// The target as an absolute path, or `None` when it cannot be resolved.
    fn path(&self, cwd: &str) -> Option<PathBuf> {
        let mut base = PathBuf::from(cwd);
        for dir in &self.dirs {
            base = join(&base, dir)?;
        }
        join(&base, &self.written)
    }
}

/// One `git worktree remove [--force] <tree>` command.
struct Remove {
    tree: Target,
    force: bool,
}

impl Remove {
    /// Refuse a removal with `--force`, or of a tree with a directory link. On
    /// Windows git follows a junction and deletes what it points at (see
    /// `ralphy_core::checkouts::unlink_shares`).
    fn judge(&self, cwd: &str) -> Result<(), Refusal> {
        let tree = self.tree.path(cwd).ok_or(Refusal::Folder)?;
        if self.force || ralphy_core::checkouts::holds_dir_link(&tree) {
            return Err(Refusal::Remove);
        }
        Ok(())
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
    let [verb, args @ ..] = rest else {
        return None;
    };
    read_worktree(verb, args, dirs)
}

/// The `git worktree <verb> <args>` command, or `None` for a verb the guard
/// does not let run and for arguments it cannot read.
fn read_worktree(verb: &str, args: &[String], dirs: Vec<String>) -> Option<GitCommand> {
    let target = |written: Option<&String>| {
        written.map(|w| Target {
            dirs,
            written: w.clone(),
        })
    };
    match verb {
        "list" | "prune" => Some(GitCommand::Harmless),
        "add" => target(add_target(args).as_ref()).map(GitCommand::Place),
        "move" => target(positionals(args).get(1).copied()).map(GitCommand::Place),
        "remove" => target(positionals(args).first().copied()).map(|tree| {
            GitCommand::Remove(Remove {
                tree,
                force: is_forced(args),
            })
        }),
        _ => None,
    }
}

/// The words of `args` that are not options: every word after `--`, and each
/// word before it that does not start with `-`.
fn positionals(args: &[String]) -> Vec<&String> {
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let before = args.iter().take(end).filter(|a| !a.starts_with('-'));
    before.chain(args.iter().skip(end + 1)).collect()
}

/// Whether the options of `git worktree remove` force it: `--force`, or `-f`
/// alone or in a cluster.
fn is_forced(args: &[String]) -> bool {
    args.iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--force" || (a.starts_with('-') && !a.starts_with("--") && a.contains('f')))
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
