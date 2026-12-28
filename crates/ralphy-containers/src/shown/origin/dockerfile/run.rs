//! The command of a `RUN` line without the values of its build arguments.
//!
//! Both builders put the arguments before the command, with no quotes (measured on
//! Docker 28.1.1): the classic one writes `|2 MODE=x TOKEN=two words /bin/sh -c make`,
//! and `BuildKit` the same after `RUN `. Only the shell says where the command starts.

use std::collections::BTreeSet;

use super::{marked, names_in};
use crate::shown::MARK;

/// The shells that a history can name before a command.
#[derive(Debug)]
pub(super) struct Shells {
    known: Vec<String>,
    /// A build argument has a shell in its value, so a shell does not say where a
    /// command starts.
    in_a_value: bool,
}

impl Default for Shells {
    fn default() -> Self {
        let known = ["/bin/sh -c", "cmd /S /C"].map(str::to_owned);
        Self {
            known: known.into(),
            in_a_value: false,
        }
    }
}

impl Shells {
    /// Adds the shell of a `SHELL` line: `[/bin/bash -o pipefail -c]`.
    pub(super) fn add(&mut self, list: &str) {
        let shell = list.trim_matches(['[', ']']).replace(['"', ','], "");
        if !shell.trim().is_empty() {
            self.known.push(shell.trim().to_owned());
        }
    }

    pub(super) fn see_value(&mut self, value: &str) {
        self.in_a_value |= self
            .known
            .iter()
            .any(|shell| value.contains(shell.as_str()));
    }

    /// What comes in `text` after one of the shells.
    fn after<'t>(&self, text: &'t str) -> Option<&'t str> {
        let mut shells = self.known.iter();
        shells.find_map(|shell| text.strip_prefix(shell.as_str())?.strip_prefix(' '))
    }

    /// The command of `text`, where `declared` are the names of the build arguments.
    /// `None` for a text with no arguments and no shell: any words can be there.
    pub(super) fn command(&self, text: &str, declared: &BTreeSet<String>) -> Option<String> {
        match text.strip_prefix('|') {
            Some(with_arguments) => Some(self.behind_arguments(with_arguments, declared)),
            None => self.after(text).map(|command| command.trim().to_owned()),
        }
    }

    fn behind_arguments(&self, with_arguments: &str, declared: &BTreeSet<String>) -> String {
        let (count, rest) = with_arguments.split_once(' ').unwrap_or_default();
        let Some((head, command)) = self.split(rest).filter(|_| !self.in_a_value) else {
            return MARK.to_owned();
        };
        let names = names_in(head, declared);
        let distinct: BTreeSet<_> = names.iter().collect();
        let is_sure = self.count(rest) == 1
            && count == names.len().to_string()
            && distinct.len() == names.len();
        let head = if is_sure {
            marked(&names)
        } else {
            MARK.to_owned()
        };
        format!("{head} {}", command.trim()).trim().to_owned()
    }

    /// The arguments and the command of `text`. A value can hold a shell too, so the
    /// command starts after the last one.
    fn split<'t>(&self, text: &'t str) -> Option<(&'t str, &'t str)> {
        let starts = self.starts(text);
        let (at, shell) = starts.max_by_key(|(at, _)| *at)?;
        let (head, command) = text.split_at_checked(at)?;
        Some((head, command.strip_prefix(shell)?))
    }

    fn count(&self, text: &str) -> usize {
        self.starts(text).count()
    }

    /// Where a shell stands in `text` as words of its own.
    fn starts<'s>(&'s self, text: &'s str) -> impl Iterator<Item = (usize, &'s str)> {
        let every = self.known.iter().map(String::as_str);
        let found = every.flat_map(|shell| text.match_indices(shell));
        found.filter(|(at, shell)| {
            let (before, from) = text.split_at_checked(*at).unwrap_or_default();
            let after = from.strip_prefix(shell).unwrap_or_default();
            (before.is_empty() || before.ends_with(char::is_whitespace))
                && after.starts_with(char::is_whitespace)
        })
    }
}
