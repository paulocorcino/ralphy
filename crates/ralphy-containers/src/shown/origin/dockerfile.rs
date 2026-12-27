//! The Dockerfile of an image, rebuilt from its history (ADR-0105 D18). Every text
//! of a layer is written here, so a value that D17 hides has one way out: none. The
//! forms are those of Docker 28.1.1 (docs/research/containers-spike-0105.md, E).

use std::collections::BTreeSet;

use bollard::models::ImageHistoryResponseItem;
use serde::Serialize;

use crate::shown::{first_program, MARK};

mod run;

use run::Shells;

/// The words of the classic builder in place of a command that it did not run.
const NOT_RUN: &str = " #(nop) ";
/// How the comment of an entry that `BuildKit` wrote starts.
const BUILDKIT: &str = "buildkit";
const STAGES_LOST: &str = "# Earlier build stages are not kept in an image.";
const NO_BASE: &str = "# The base image was not found on this host.";
const NO_COMMAND: &str = "# A layer with no command.";

/// One layer of an image: the instruction that made it, and what it added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layer {
    pub text: String,
    /// In bytes; 0 for an instruction that adds no file.
    pub size: Option<u64>,
}

/// A Dockerfile that is close to the lost one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RebuiltDockerfile {
    pub lines: Vec<RebuiltLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RebuiltLine {
    pub text: String,
    /// An image does not keep all that this line had.
    pub lost: bool,
}

/// The image of this host that another one starts from.
#[derive(Debug, Clone)]
pub(crate) struct Base {
    pub(crate) name: String,
    /// The entries of its history, which are the oldest ones of the image.
    pub(crate) entries: usize,
}

/// What the image and the container say beside the history.
#[derive(Debug, Default)]
pub(super) struct Known {
    /// The names that a line may show before a `=`: a word of a value can look like one.
    pub(super) variables: BTreeSet<String>,
    pub(super) labels: BTreeSet<String>,
    /// The `Cmd` of the image, which the entry of a commit has as its text.
    pub(super) command: Vec<String>,
    /// The image has an entrypoint, so the words of `command` are its arguments.
    pub(super) has_entrypoint: bool,
}

/// The layers of an image, the newest first as the engine gives them, and its
/// Dockerfile. `None` when the engine gave no history.
pub(super) fn rebuilt(
    history: &[ImageHistoryResponseItem],
    base: Option<&Base>,
    known: &Known,
) -> Option<(Vec<Layer>, RebuiltDockerfile)> {
    if history.is_empty() {
        return None;
    }
    let mut reader = Reader::of(history, known);
    let oldest_first = history.iter().rev();
    let steps = oldest_first.map(|entry| (reader.line(entry), size(entry)));
    let mut steps: Vec<(RebuiltLine, Option<u64>)> = steps.collect();
    let mut lines = vec![lost(STAGES_LOST.to_owned())];
    match base {
        Some(base) => {
            let own = steps.split_off(base.entries.min(steps.len()));
            let sizes = steps.iter().filter_map(|(_, size)| *size);
            steps = vec![(kept(format!("FROM {}", base.name)), Some(sizes.sum()))];
            steps.extend(own);
        }
        None => lines.push(lost(NO_BASE.to_owned())),
    }
    let newest_first = steps.iter().rev();
    let layers = newest_first.map(|(line, size)| Layer {
        text: line.text.clone(),
        size: *size,
    });
    let layers = layers.collect();
    lines.extend(steps.into_iter().map(|(line, _)| line));
    Some((layers, RebuiltDockerfile { lines }))
}

fn size(entry: &ImageHistoryResponseItem) -> Option<u64> {
    u64::try_from(entry.size).ok()
}

fn kept(text: String) -> RebuiltLine {
    RebuiltLine { text, lost: false }
}

fn lost(text: String) -> RebuiltLine {
    RebuiltLine { text, lost: true }
}

/// What an instruction does with its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Instruction {
    Run,
    /// `ENV` and `LABEL`: pairs of a name and a value.
    Env,
    Label,
    Arg,
    Entrypoint,
    Cmd,
    /// `COPY` and `ADD`: the image does not keep what they copied from.
    Copy,
    /// `EXPOSE` and `VOLUME`: a list in the words of the builder.
    List,
    Shell,
    /// `HEALTHCHECK` and `ONBUILD`: all of it can be a value.
    Hidden,
    Plain,
}

impl Instruction {
    fn of(word: &str) -> Option<Self> {
        Some(match word.to_ascii_uppercase().as_str() {
            "RUN" => Self::Run,
            "ENV" => Self::Env,
            "LABEL" => Self::Label,
            "ARG" => Self::Arg,
            "ENTRYPOINT" => Self::Entrypoint,
            "CMD" => Self::Cmd,
            "COPY" | "ADD" => Self::Copy,
            "EXPOSE" | "VOLUME" => Self::List,
            "SHELL" => Self::Shell,
            "HEALTHCHECK" | "ONBUILD" => Self::Hidden,
            "USER" | "WORKDIR" | "STOPSIGNAL" | "MAINTAINER" => Self::Plain,
            _ => return None,
        })
    }
}

/// The text of one entry, in its parts.
struct Line<'t> {
    text: &'t str,
    /// `None` for a text that is not surely an instruction.
    instruction: Option<Instruction>,
    word: &'t str,
    rest: &'t str,
    /// A builder says that it wrote the text, so it is not the `Cmd` of a container.
    is_by_builder: bool,
}

impl<'t> Line<'t> {
    fn of(entry: &'t ImageHistoryResponseItem) -> Self {
        let text = entry.created_by.trim();
        let text = text.strip_suffix("# buildkit").unwrap_or(text).trim_end();
        let not_run = text.split_once(NOT_RUN).map(|(_, rest)| rest.trim());
        let is_by_builder = not_run.is_some() || entry.comment.starts_with(BUILDKIT);
        let text = not_run.unwrap_or(text);
        let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        // `env TOKEN=x node` can be the `Cmd` of a container that was committed.
        let is_sure = is_by_builder || word.chars().all(|c| c.is_ascii_uppercase());
        Self {
            text,
            instruction: Instruction::of(word).filter(|_| is_sure),
            word,
            rest: rest.trim(),
            is_by_builder,
        }
    }
}

/// Reads the entries of one history, the oldest first.
struct Reader<'a> {
    known: &'a Known,
    /// The names of the build arguments so far.
    arguments: BTreeSet<String>,
    shells: Shells,
    /// The words of `CMD` are then arguments, the first one too.
    has_entrypoint: bool,
}

impl<'a> Reader<'a> {
    fn of(history: &[ImageHistoryResponseItem], known: &'a Known) -> Self {
        let sets = |entry: &ImageHistoryResponseItem| {
            let line = Line::of(entry);
            line.instruction == Some(Instruction::Entrypoint) && line.rest != "[]"
        };
        Self {
            known,
            arguments: BTreeSet::new(),
            shells: Shells::default(),
            has_entrypoint: known.has_entrypoint || history.iter().any(sets),
        }
    }

    fn line(&mut self, entry: &ImageHistoryResponseItem) -> RebuiltLine {
        let line = Line::of(entry);
        if line.text.is_empty() {
            return lost(NO_COMMAND.to_owned());
        }
        if !line.is_by_builder && self.is_of_a_commit(line.text) {
            return lost(format!("RUN {}", self.committed()));
        }
        // The classic builder writes only the command of a `RUN`.
        let of_run = (Instruction::Run, "RUN", line.text);
        let (instruction, word, rest) = line
            .instruction
            .map_or(of_run, |instruction| (instruction, line.word, line.rest));
        let word = word.to_ascii_uppercase();
        let Some(shown) = self.shown(instruction, rest) else {
            // `BuildKit` writes the words of a `RUN` with no shell as they are.
            if line.is_by_builder && line.instruction.is_some() {
                return kept(format!("{word} {rest}"));
            }
            return lost(format!("{word} {MARK}"));
        };
        let text = format!("{word} {shown}");
        if instruction == Instruction::Copy {
            lost(text)
        } else {
            kept(text)
        }
    }

    /// Whether `text` is the `Cmd` of a container that was committed: the engine writes
    /// it as the text of the new layer, and the new image has it as its `Cmd`.
    fn is_of_a_commit(&self, text: &str) -> bool {
        text == self.known.command.join(" ").trim()
    }

    /// The program of a committed container. With an entrypoint its first word is an
    /// argument too.
    fn committed(&self) -> String {
        let first = self.known.command.first();
        let first = first.filter(|_| !self.has_entrypoint);
        let Some((word, rest)) = first.and_then(|first| first_program(first)) else {
            return MARK.to_owned();
        };
        if rest.is_empty() && self.known.command.len() == 1 {
            word.to_owned()
        } else {
            format!("{word} {MARK}")
        }
    }

    /// What may be shown after the word of `instruction`; `None` for a `RUN` in a form
    /// that is not known.
    fn shown(&mut self, instruction: Instruction, rest: &str) -> Option<String> {
        Some(match instruction {
            Instruction::Run => return self.shells.command(rest, &self.arguments),
            Instruction::Env => pairs(rest, &self.known.variables),
            Instruction::Label => pairs(rest, &self.known.labels),
            Instruction::Arg => self.argument(rest),
            Instruction::Entrypoint => program(rest, false),
            Instruction::Cmd => program(rest, self.has_entrypoint),
            Instruction::Copy => copied(rest),
            Instruction::List => list(rest),
            Instruction::Shell => {
                self.shells.add(rest);
                shell(rest)
            }
            Instruction::Hidden => MARK.to_owned(),
            Instruction::Plain => rest.to_owned(),
        })
    }

    /// `ARG`: every word before the first `=` is a name, and nothing after it surely is.
    fn argument(&mut self, rest: &str) -> String {
        self.shells.see_value(rest);
        let (names, value) = match rest.split_once('=') {
            Some((names, _)) => (names, format!("={MARK}")),
            None => (rest, String::new()),
        };
        let words = names.split_whitespace().map(str::to_owned);
        self.arguments.extend(words);
        format!("{names}{value}")
    }
}

/// `A=1 B=two words` with a mark for each value. The builders write the values
/// with no quotes, so a name after the first one must be in `known`.
fn pairs(rest: &str, known: &BTreeSet<String>) -> String {
    let first = rest.split_once('=').map(|(name, _)| name);
    let Some(first) = first.filter(|name| !name.contains(char::is_whitespace)) else {
        return MARK.to_owned();
    };
    let mut names = vec![first];
    for name in names_in(rest, known) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    marked(&names)
}

/// The names of `known` that stand before a `=` in `text`.
fn names_in<'a>(text: &'a str, known: &BTreeSet<String>) -> Vec<&'a str> {
    let words = text.split_whitespace();
    let names = words.filter_map(|word| Some(word.split_once('=')?.0));
    names.filter(|name| known.contains(*name)).collect()
}

fn marked(names: &[&str]) -> String {
    let pairs = names.iter().map(|name| format!("{name}={MARK}"));
    pairs.collect::<Vec<_>>().join(" ")
}

/// `["node" "server.js"]` with its program only. In place of a list that cannot be
/// read, and of the arguments of an entrypoint, there is a mark.
fn program(rest: &str, only_arguments: bool) -> String {
    if rest == "[]" {
        return rest.to_owned();
    }
    let Some((word, has_more)) = first_word(rest) else {
        return MARK.to_owned();
    };
    match (only_arguments, has_more) {
        (true, _) => format!("[{MARK}]"),
        (false, true) => format!("[\"{word}\", {MARK}]"),
        (false, false) => format!("[\"{word}\"]"),
    }
}

/// `[/bin/bash -o pipefail -c]` with its program only.
fn shell(rest: &str) -> String {
    let list = rest.trim_matches(['[', ']']).replace(['"', ','], " ");
    let program = first_program(&list).map_or("", |(program, _)| program);
    format!("[{program} {MARK}]")
}

/// The first word of the list `rest`, and whether something comes after it.
fn first_word(rest: &str) -> Option<(&str, bool)> {
    let list = rest.strip_prefix("[\"")?.strip_suffix(']')?;
    let mut is_escaped = false;
    let end = list.find(|c: char| {
        let ends = c == '"' && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        ends
    })?;
    let (text, after) = list.split_at_checked(end)?;
    // One text can be a whole command line.
    let (word, rest) = first_program(text)?;
    Some((word, !rest.is_empty() || after.len() > 1))
}

/// `file:<hash> in /srv` of the classic builder as `file:<hash> /srv`. An address can
/// hold a password.
fn copied(rest: &str) -> String {
    let words = rest.split_whitespace().filter(|word| *word != "in");
    let words = words.map(|word| if word.contains("://") { MARK } else { word });
    words.collect::<Vec<_>>().join(" ")
}

/// `map[80/tcp:{}]` and `[/data]` as in a Dockerfile.
fn list(rest: &str) -> String {
    let inside = rest.strip_prefix("map").unwrap_or(rest);
    inside.replace(['[', ']'], "").replace(":{}", "")
}
