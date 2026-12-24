//! The examples at the end of the `--help` of each command. `-h` does not
//! show them. Each example is the task an agent wants, then one command line;
//! `llms.txt` uses the same form.

use std::fmt::Write as _;

use crate::WRITE_TO_STRING;

mod machine;
mod queue;
mod settings;
mod start;

/// One example: the task, said as what the reader wants, and the command.
pub(super) type Example = (&'static str, &'static str);

/// The examples of one command, by its path under `ralphy` (`vault run`).
pub(super) type CommandExamples = (&'static str, &'static [Example]);

/// Every table of examples, one per group of commands.
pub(super) const TABLES: [&[CommandExamples]; 4] = [
    start::EXAMPLES,
    queue::EXAMPLES,
    settings::EXAMPLES,
    machine::EXAMPLES,
];

/// `cmd` and its subcommands, each with its examples in `--help`.
pub(super) fn with_examples(cmd: clap::Command) -> clap::Command {
    attach(cmd, "")
}

fn attach(cmd: clap::Command, path: &str) -> clap::Command {
    let cmd = match examples_of(path) {
        Some(examples) => {
            let text = render(&cmd, examples);
            cmd.after_long_help(text)
        }
        None => cmd,
    };
    cmd.mut_subcommands(|sub| {
        let sub_path = format!("{path} {}", sub.get_name());
        attach(sub, sub_path.trim_start())
    })
}

fn examples_of(path: &str) -> Option<&'static [Example]> {
    TABLES
        .iter()
        .flat_map(|table| table.iter())
        .find(|(name, _)| *name == path)
        .map(|(_, examples)| *examples)
}

fn render(cmd: &clap::Command, examples: &[Example]) -> String {
    let header = cmd.get_styles().get_header();
    let mut text = format!("{}Examples:{}\n", header.render(), header.render_reset());
    for (task, line) in examples {
        writeln!(text, "  # {task}\n  {line}\n").expect(WRITE_TO_STRING);
    }
    text.trim_end().to_owned()
}
