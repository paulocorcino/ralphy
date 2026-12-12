//! The project lines of `ralphy doctor`: a project on a disk that sends no
//! change events, a project registered on two daemons of the fleet, and the
//! git read cost of each repo. `missing_required` never counts them.

use std::path::Path;

use ralphy_daemon::registry;
use ralphy_daemon::watch::{fs_class, FsClass, SLOW_DISK_POLL};
use ralphy_daemon::{EXPENSIVE_READ, SLOW_REFRESH};
use serde::{Deserialize, Serialize};

/// What a project line says. A closed set: a new note changes every match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ProjectNote {
    SlowDisk,
    RegisteredTwice,
    ReadCost,
    ExpensiveRead,
}

impl ProjectNote {
    /// The tag of the line: `warn` when it asks the operator to look at something.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::SlowDisk | Self::RegisteredTwice | Self::ExpensiveRead => "warn",
            Self::ReadCost => "ok  ",
        }
    }
}

/// One line about one project, with the words the operator reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProjectLine {
    pub project: String,
    pub note: ProjectNote,
    pub text: String,
}

/// A project registered on this machine: its name and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalProject {
    pub project: String,
    pub path: String,
}

/// One row of `/api/fleet` as the doctor reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct FleetRow {
    #[serde(default)]
    pub local: bool,
    #[serde(default)]
    pub daemon_name: String,
    #[serde(default)]
    pub environment: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub path: String,
}

/// The reply of `/api/fleet`, reduced to the rows.
#[derive(Debug, Deserialize)]
pub(crate) struct FleetReply {
    #[serde(default)]
    pub repos: Vec<FleetRow>,
}

/// One row of `/api/repos` as the doctor reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct RepoCostRow {
    #[serde(default)]
    pub name: String,
    /// The moving average of the repo's git reads; absent before the first read.
    #[serde(default)]
    pub read_ms: Option<u32>,
}

// The text says "every minute".
const _: () = assert!(SLOW_REFRESH.as_secs() == 60);

/// One line per repo that has a read cost; an expensive one says it is read
/// in the background.
pub(crate) fn read_cost_lines(rows: &[RepoCostRow]) -> Vec<ProjectLine> {
    rows.iter()
        .filter_map(|row| Some((row, row.read_ms?)))
        .map(|(row, ms)| {
            let project = row.name.clone();
            if u128::from(ms) > EXPENSIVE_READ.as_millis() {
                let text = format!(
                    "{project} takes about {ms} ms to read with git, so Ralphy reads it \
                     in the background every minute and its row can be up to a minute old."
                );
                ProjectLine {
                    project,
                    note: ProjectNote::ExpensiveRead,
                    text,
                }
            } else {
                let text = format!("{project} takes about {ms} ms to read with git.");
                ProjectLine {
                    project,
                    note: ProjectNote::ReadCost,
                    text,
                }
            }
        })
        .collect()
}

/// The sentence for a project on a disk that sends no change events. One text
/// for the doctor and for `daemon add`.
pub(crate) fn slow_disk_text(project: &str) -> String {
    format!(
        "{project} is on a disk that does not report file changes (a network or WSL drive). \
         Ralphy checks it for changes every {} seconds, and git is slow there.",
        SLOW_DISK_POLL.as_secs()
    )
}

fn twice_text(project: &str, daemon: &str, path: &str) -> String {
    format!(
        "{project} is also registered on {daemon} at {path}. Both read the same folder; \
         keep it on one of them."
    )
}

/// The projects in this machine's registry; empty when it cannot be read.
pub(crate) fn local_projects() -> Vec<LocalProject> {
    let store = match registry::repos_toml_path().and_then(|p| registry::load_from(&p)) {
        Ok(store) => store,
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "the registry could not be read");
            return Vec::new();
        }
    };
    store
        .repos
        .iter()
        .map(|(key, entry)| LocalProject {
            project: registry::project_name(entry.project_identity(key), &entry.path),
            path: entry.path.clone(),
        })
        .collect()
}

/// The lines for `local` and the peer rows of `fleet`. `class` answers for the
/// disk of a path; the slow-disk lines come first, then the registered-twice ones.
pub(crate) fn project_lines(
    local: &[LocalProject],
    fleet: &[FleetRow],
    class: impl Fn(&Path) -> FsClass,
) -> Vec<ProjectLine> {
    let slow = local
        .iter()
        .filter(|p| class(Path::new(&p.path)) == FsClass::SendsNone)
        .map(|p| ProjectLine {
            project: p.project.clone(),
            note: ProjectNote::SlowDisk,
            text: slow_disk_text(&p.project),
        });
    let twice = local.iter().flat_map(|p| {
        fleet
            .iter()
            .filter(|row| !row.local && row.project == p.project)
            .filter(|row| same_folder(&row.path, &p.path))
            .map(|row| ProjectLine {
                project: p.project.clone(),
                note: ProjectNote::RegisteredTwice,
                text: twice_text(&p.project, daemon_label(row), &row.path),
            })
    });
    slow.chain(twice).collect()
}

/// The lines for this machine, with the real disk classifier.
pub(crate) fn machine_project_lines(fleet: &[FleetRow]) -> Vec<ProjectLine> {
    project_lines(&local_projects(), fleet, fs_class)
}

fn daemon_label(row: &FleetRow) -> &str {
    if row.daemon_name.is_empty() {
        &row.environment
    } else {
        &row.daemon_name
    }
}

/// Whether two paths name one folder through the WSL drive mapping: one is
/// `/mnt/<d>/<rest>` and the other `<D>:/<rest>`, with the case folded. Two paths
/// of the same shape are two folders, as on two machines.
pub(crate) fn same_folder(a: &str, b: &str) -> bool {
    let (a, b) = (normal(a), normal(b));
    a.mapped != b.mapped && a.text == b.text
}

struct Normal {
    text: String,
    /// The path came from a `/mnt/<d>/` path.
    mapped: bool,
}

fn normal(path: &str) -> Normal {
    let slashed = path.replace('\\', "/").to_lowercase();
    let plain = slashed.strip_prefix("//?/").unwrap_or(&slashed);
    let (text, mapped) = match plain.strip_prefix("/mnt/").and_then(drive_and_rest) {
        Some((drive, rest)) => (format!("{drive}:{rest}"), true),
        None => (plain.to_owned(), false),
    };
    Normal {
        text: text.trim_end_matches('/').to_owned(),
        mapped,
    }
}

/// `c/dev/x` gives `('c', "/dev/x")`; a first part that is not one letter gives `None`.
fn drive_and_rest(text: &str) -> Option<(char, &str)> {
    let mut chars = text.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    let rest = chars.as_str();
    (rest.is_empty() || rest.starts_with('/')).then_some((drive, rest))
}

#[cfg(test)]
mod tests;
