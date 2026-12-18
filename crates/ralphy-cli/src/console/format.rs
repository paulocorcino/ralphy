//! The text of `ralphy console`: the tables and the detail of one console.

use std::fmt::Write as _;

use super::{Console, Processes, Row};
use crate::WRITE_TO_STRING;

const BYTES_PER_MB: u64 = 1_048_576;

/// A size in bytes as megabytes; `-` when it is unknown.
fn megabytes(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || "-".to_owned(),
        |b| format!("{} MB", b.saturating_add(BYTES_PER_MB / 2) / BYTES_PER_MB),
    )
}

/// A time of CPU in milliseconds as seconds; `-` when it is unknown.
fn seconds(ms: Option<u64>) -> String {
    ms.map_or_else(
        || "-".to_owned(),
        |ms| format!("{}.{} s", ms / 1000, ms % 1000 / 100),
    )
}

fn number(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

/// Lines of cells, each column as wide as its widest cell.
fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = head
        .iter()
        .enumerate()
        .map(|(i, title)| {
            rows.iter()
                .filter_map(|row| row.get(i))
                .map(|cell| cell.chars().count())
                .chain([title.chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut text = String::new();
    let head: Vec<String> = head.iter().map(|h| (*h).to_owned()).collect();
    for cells in std::iter::once(&head).chain(rows) {
        let line: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        writeln!(text, "{}", line.join("  ").trim_end()).expect(WRITE_TO_STRING);
    }
    text
}

/// What a console is called: its name, else its repo.
pub(super) fn label(console: &Console) -> &str {
    console
        .name
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(&console.repo)
}

/// The table of `ralphy console list`.
pub(super) fn list_table(consoles: &[Console]) -> String {
    let rows: Vec<Vec<String>> = consoles
        .iter()
        .map(|console| {
            let block = console.processes.as_ref();
            vec![
                console.id.to_string(),
                label(console).to_owned(),
                console.agent.clone(),
                block.map_or_else(|| "-".to_owned(), |p| p.mode.clone()),
                number(block.map(|p| p.count)),
                megabytes(block.and_then(|p| p.memory)),
            ]
        })
        .collect();
    table(
        &["ID", "NAME", "AGENT", "MODE", "PROCESSES", "MEMORY"],
        &rows,
    )
}

/// The table of `ralphy console processes`.
pub(super) fn rows_table(rows: &[Row]) -> String {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            vec![
                row.pid.to_string(),
                row.kind.clone(),
                number(row.parent),
                megabytes(row.memory),
                seconds(row.cpu_ms),
                if row.left_at.is_some() {
                    "left"
                } else {
                    "running"
                }
                .to_owned(),
                row.exe.as_deref().map_or_else(|| "-".to_owned(), file_name),
            ]
        })
        .collect();
    table(
        &["PID", "KIND", "PARENT", "MEMORY", "CPU", "STATE", "PROGRAM"],
        &cells,
    )
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

/// The detail of `ralphy console show`.
pub(super) fn detail(console: &Console) -> String {
    let mut text = String::new();
    let mut line = |name: &str, value: String| {
        writeln!(text, "{name:<11}{value}").expect(WRITE_TO_STRING);
    };
    line("console", format!("{} ({})", console.id, label(console)));
    line("repo", console.repo.clone());
    line("agent", console.agent.clone());
    match console.processes.as_ref() {
        Some(p) => processes_lines(p, &mut line),
        None => line("mode", "-".to_owned()),
    }
    text
}

fn processes_lines(p: &Processes, line: &mut impl FnMut(&str, String)) {
    let reach = if p.complete {
        "every process"
    } else {
        "the process tree only"
    };
    line("mode", format!("{} ({reach})", p.mode));
    line("processes", p.count.to_string());
    line("work", number(p.work));
    line("memory", megabytes(p.memory));
    line("commit", megabytes(p.commit));
    line("cpu", seconds(p.cpu_ms));
}
