//! The `top` view of the `detail` level (ADR-0107 D4, D6): the process table,
//! read every 5 s while a view holds it, ranked against the table before it,
//! with the path, the owner and "Belongs to" of the rows shown only.

use std::collections::{BTreeMap, HashMap};
use std::sync::Weak;
use std::time::{Duration, Instant};

use ralphy_machine::top::{not_ranked, rank, Process, Ranked, Sort};
use ralphy_machine::{cgroup, owner, services, Known, Unknown};
use ralphy_proc_util::process::{self, ProcessEntry, StartTime};
use serde_json::{json, Map, Value};

use super::belongs::{belongs_to, BelongsTo};
use super::views::{head, insert_known, object, DetailReads, View, FIRST_READING};
use super::wire::reason;
use crate::session::{SessionId, SessionInfo, SessionManager};

/// How many processes a sort shows.
const SHOWN: usize = 10;

/// The console that holds a process `(pid, start)`, with the name to show.
pub(crate) type ConsoleOf = Box<dyn Fn(u32, StartTime) -> Option<ConsoleRef> + Send>;

/// A console of this daemon, as a row of the view names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConsoleRef {
    pub(crate) id: SessionId,
    pub(crate) label: String,
}

/// The console of each process, asked of the process registry of `sessions`;
/// none once the sessions are gone.
pub(super) fn consoles_of(sessions: Weak<SessionManager>) -> ConsoleOf {
    Box::new(move |pid, start| {
        let sessions = sessions.upgrade()?;
        let id = sessions.registry().console_of(pid, start)?;
        let label = sessions
            .get(id)
            .map_or_else(|| id.to_string(), |info| label_of(&info));
        Some(ConsoleRef { id, label })
    })
}

/// A console's name in a row: its repository and its agent.
fn label_of(info: &SessionInfo) -> String {
    let repo = info.repo.rsplit(['/', '\\']).next().unwrap_or(&info.repo);
    format!("{repo} ({})", info.agent)
}

/// Which rows a frame of the view carries, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sorted {
    /// A page's frame: the rows of the sort it chose.
    One(Sort),
    /// A main daemon's upstream: the rows of each sort, so each page picks its own.
    Each,
}

/// One table and when it was read.
#[derive(Debug, Clone)]
pub(super) struct Table {
    pub(super) at: Instant,
    pub(super) processes: Vec<Process>,
}

impl Table {
    /// The processes of `previous`, and the time from it to `at`.
    pub(super) fn since(previous: Option<&Self>, at: Instant) -> (&[Process], Duration) {
        previous.map_or((&[][..], Duration::ZERO), |table| {
            (&table.processes[..], at.duration_since(table.at))
        })
    }
}

/// The logical CPUs a share of the machine counts; 0 when not known.
pub(super) fn logical_cpus() -> u32 {
    ralphy_machine::describe().logical_cpus.unwrap_or(0)
}

/// What the view read: the last table, kept to make the next rates, and the
/// rows of each sort.
#[derive(Debug, Clone, Default)]
pub(super) struct TopReads {
    pub(super) table: Option<Table>,
    pub(super) rows: Option<Known<BTreeMap<Sort, Vec<Row>>>>,
}

/// One process shown, with what is read for the rows shown only.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub(super) ranked: Ranked,
    pub(super) about: About,
}

#[derive(Debug, Clone)]
pub(super) struct About {
    pub(super) path: Known<String>,
    pub(super) owner: Known<String>,
    pub(super) belongs: BelongsTo,
    /// The console of [`BelongsTo::Console`], with its name.
    pub(super) console: Option<ConsoleRef>,
}

/// Reads the process table and ranks it against `previous`.
pub(super) fn read(previous: Option<&Table>, consoles: &ConsoleOf) -> TopReads {
    tracing::debug!("machine: the process table is read");
    let at = Instant::now();
    let entries: Vec<ProcessEntry> = match process::table() {
        Ok(entries) => entries
            .into_iter()
            .filter(|e| !is_idle(e.pid, cfg!(windows)))
            .collect(),
        Err(e) => {
            let why = if e.kind() == std::io::ErrorKind::Unsupported {
                Unknown::NotSupported
            } else {
                Unknown::Failed
            };
            return TopReads {
                table: None,
                rows: Some(Err(why)),
            };
        }
    };
    let processes: Vec<Process> = entries.iter().map(process_of).collect();
    let rows = rows_by_sort(previous, &processes, at, &entries, consoles);
    TopReads {
        table: Some(Table { at, processes }),
        rows: Some(Ok(rows)),
    }
}

/// Whether `pid` is the Idle process of Windows, whose CPU time is the time
/// no process ran. PID 0 of macOS is its kernel, which does run.
fn is_idle(pid: u32, windows: bool) -> bool {
    windows && pid == 0
}

pub(super) fn process_of(entry: &ProcessEntry) -> Process {
    Process {
        pid: entry.pid,
        start: entry.start.map(StartTime::stored),
        name: entry.name.clone(),
        cpu_ms: entry.cpu_ms,
        memory: entry.memory,
        io_bytes: entry
            .io
            .and_then(|io| io.read_bytes.checked_add(io.write_bytes)),
    }
}

/// The rows shown of each sort. A process shown by two sorts is read once.
fn rows_by_sort(
    previous: Option<&Table>,
    now: &[Process],
    at: Instant,
    entries: &[ProcessEntry],
    consoles: &ConsoleOf,
) -> BTreeMap<Sort, Vec<Row>> {
    let (earlier, elapsed) = Table::since(previous, at);
    let cpus = logical_cpus();
    let pairs: Vec<(u32, Option<u32>)> = entries.iter().map(|e| (e.pid, e.parent)).collect();
    // A failed read of the services names none: those processes belong to nothing.
    let services = services::read(&pairs).unwrap_or_default();
    let mut read: HashMap<(u32, Option<u64>), About> = HashMap::new();
    Sort::ALL
        .into_iter()
        .map(|sort| {
            let ranked = rank(earlier, now, elapsed, cpus, sort);
            let rows = ranked.into_iter().take(SHOWN).map(|ranked| {
                let about = read
                    .entry((ranked.pid, ranked.start))
                    .or_insert_with(|| about(&ranked, &services, consoles))
                    .clone();
                Row { ranked, about }
            });
            (sort, rows.collect())
        })
        .collect()
}

fn about(ranked: &Ranked, services: &services::Services, consoles: &ConsoleOf) -> About {
    let pid = ranked.pid;
    let console = ranked
        .start
        .and_then(|start| consoles(pid, StartTime::from_stored(start)));
    let cgroup = match console {
        Some(_) => None,
        None => cgroup::read(pid).ok().flatten(),
    };
    let path = ralphy_proc_util::pid::exe_of_pid(pid)
        .map(|path| path.display().to_string())
        .filter(|path| !path.is_empty())
        .ok_or(Unknown::NotAllowed);
    About {
        path,
        owner: owner::of(pid).and_then(|name| not_empty(Some(name))),
        belongs: belongs_to(
            console.as_ref().map(|c| c.id),
            cgroup.as_ref(),
            services.of(pid),
        ),
        console,
    }
}

/// A text the system gave; an empty one is not known.
pub(super) fn not_empty(text: Option<String>) -> Known<String> {
    text.filter(|text| !text.is_empty())
        .ok_or(Unknown::NotAllowed)
}

/// The frame of the view: the rows of the sort a page chose, or of each sort.
pub(super) fn section(reads: &DetailReads, sorted: Sorted) -> Value {
    let mut frame = head(View::Top, reads.at_ms);
    let mut unknown = Map::new();
    let gpu = reads.gpu.as_ref().and_then(|gpu| gpu.processes.as_ref());
    let rows = match &reads.top.rows {
        None => Err(FIRST_READING),
        Some(Err(why)) => Err(reason(*why)),
        Some(Ok(by_sort)) => Ok(by_sort),
    };
    match sorted {
        Sorted::One(sort) => {
            frame.insert("sort".to_owned(), sort.word().into());
            let rows = rows.map(|by_sort| rows_value(by_sort.get(&sort), gpu));
            insert_known(&mut frame, &mut unknown, "rows", rows);
        }
        Sorted::Each => {
            let sorts = rows.map(|by_sort| {
                let each = Sort::ALL
                    .map(|sort| (sort.word().to_owned(), rows_value(by_sort.get(&sort), gpu)));
                Value::Object(each.into_iter().collect())
            });
            insert_known(&mut frame, &mut unknown, "sorts", sorts);
        }
    }
    if let Some(table) = &reads.top.table {
        let counts = Sort::ALL.map(|sort| {
            let count = not_ranked(&table.processes, sort);
            (sort.word().to_owned(), count.into())
        });
        let counts = Value::Object(counts.into_iter().collect());
        frame.insert("not_ranked".to_owned(), counts);
    }
    frame.insert("unknown".to_owned(), Value::Object(unknown));
    Value::Object(frame)
}

/// The GPU share of each process, on a system that gives it.
type ProcessGpu<'a> = Option<&'a HashMap<u32, f64>>;

fn rows_value(rows: Option<&Vec<Row>>, gpu: ProcessGpu<'_>) -> Value {
    let rows = rows.into_iter().flatten();
    Value::Array(rows.map(|row| row_value(row, gpu)).collect())
}

fn row_value(row: &Row, gpu: ProcessGpu<'_>) -> Value {
    let ranked = &row.ranked;
    let (name, name_why) = known(not_empty(ranked.name.clone()));
    let (path, path_why) = known(row.about.path.clone());
    let (owner, owner_why) = known(row.about.owner.clone());
    let (cpu, cpu_why) = rate(ranked.cpu);
    let (memory, memory_why) = known(ranked.memory);
    let (io, io_why) = rate(ranked.io);
    let mut fields = vec![
        ("pid", ranked.pid.into()),
        ("name", name),
        ("path", path),
        ("owner", owner),
        ("cpu", cpu),
        ("memory", memory),
        ("io", io),
        (
            "belongs",
            belongs_value(&row.about.belongs, row.about.console.as_ref()),
        ),
    ];
    // A process with no engine in the table uses no GPU.
    if let Some(shares) = gpu {
        let share = shares.get(&ranked.pid).copied().unwrap_or(0.0);
        fields.push(("gpu", share.into()));
    }
    let unknowns = vec![
        ("name", name_why),
        ("path", path_why),
        ("owner", owner_why),
        ("cpu", cpu_why),
        ("memory", memory_why),
        ("io", io_why),
    ];
    object(fields, unknowns)
}

/// A value, or `null` and the reason word of it.
pub(super) fn known<T: Into<Value>>(value: Known<T>) -> (Value, Option<&'static str>) {
    match value {
        Ok(value) => (value.into(), None),
        Err(why) => (Value::Null, Some(reason(why))),
    }
}

/// A rate, or `null` and the reason word of it: a first reading has none yet.
pub(super) fn rate<T: Into<Value>>(value: Known<Option<T>>) -> (Value, Option<&'static str>) {
    match value {
        Ok(Some(value)) => (value.into(), None),
        Ok(None) => (Value::Null, Some(FIRST_READING)),
        Err(why) => (Value::Null, Some(reason(why))),
    }
}

/// "Belongs to" on the wire: `{kind, label}`, and `console` for a console.
pub(super) fn belongs_value(belongs: &BelongsTo, console: Option<&ConsoleRef>) -> Value {
    match belongs {
        BelongsTo::Console(id) => {
            let label = console.map(|c| c.label.clone());
            json!({ "kind": "console", "label": label, "console": id })
        }
        BelongsTo::Container(container) => json!({
            "kind": "container",
            "label": format!("{} {}", container.engine.word(), container.id),
        }),
        BelongsTo::Service(names) => json!({ "kind": "service", "label": names.join(", ") }),
        BelongsTo::Unknown => json!({ "kind": "unknown" }),
    }
}

#[cfg(test)]
mod tests;
