//! The Linux cgroup leaf of a console, inside the unit cgroup that systemd
//! delegates to the daemon. Free of `cfg`: each step is a file read or write,
//! so the tests run on every platform against a temporary directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Context as _;

use super::Totals;

/// The leaf the daemon moves itself into: a cgroup that holds a process cannot
/// give controllers to its children.
const DAEMON_LEAF: &str = "daemon";
/// The controllers a console leaf needs: `memory.*` and `pids.*` files.
const CONTROLLERS: &str = "+memory +pids";
const PROCS: &str = "cgroup.procs";
const SUBTREE_CONTROL: &str = "cgroup.subtree_control";
/// How long a dropped leaf waits for `cgroup.kill`, which acts asynchronously.
const EMPTY_WAIT: Duration = Duration::from_millis(500);

/// The unit cgroup directory under `sys_fs_cgroup`, from the text of
/// `/proc/self/cgroup`. A daemon already in the `daemon` leaf names its unit.
/// `None` without a cgroup v2 line, or in the root cgroup.
pub fn unit_dir(proc_self_cgroup: &str, sys_fs_cgroup: &Path) -> Option<PathBuf> {
    let path = proc_self_cgroup
        .lines()
        .find_map(|line| line.strip_prefix("0::"))?
        .trim()
        .trim_matches('/');
    let unit = path
        .strip_suffix(DAEMON_LEAF)
        .and_then(|rest| rest.strip_suffix('/'))
        .unwrap_or(path);
    if unit.is_empty() {
        return None;
    }
    Some(
        unit.split('/')
            .fold(sys_fs_cgroup.to_path_buf(), |dir, part| dir.join(part)),
    )
}

/// One step that prepares the unit cgroup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Make a directory; one that exists already is kept.
    MakeDir(PathBuf),
    Write {
        file: PathBuf,
        text: String,
    },
    /// Move each process still listed in `from` to `to`: the children the
    /// daemon started before the prepare, and the ones they fork meanwhile.
    /// A process that ended meanwhile is skipped.
    MoveRest {
        from: PathBuf,
        to: PathBuf,
    },
}

impl Step {
    fn run(&self) -> anyhow::Result<()> {
        match self {
            Self::MakeDir(dir) => make_dir(dir).with_context(|| format!("make {}", dir.display())),
            Self::Write { file, text } => {
                fs::write(file, text).with_context(|| format!("write {}", file.display()))
            }
            Self::MoveRest { from, to } => move_rest(from, to)
                .with_context(|| format!("move {} to {}", from.display(), to.display())),
        }
    }
}

fn move_rest(from: &Path, to: &Path) -> io::Result<()> {
    let mut moved = std::collections::BTreeSet::new();
    for _ in 0..MOVE_ROUNDS {
        let listed = fs::read_to_string(from)?;
        let new: Vec<&str> = listed
            .split_whitespace()
            .filter(|pid| !moved.contains(*pid))
            .collect();
        if new.is_empty() {
            break;
        }
        for pid in new {
            let mut file = fs::OpenOptions::new().append(true).open(to)?;
            unless_ended(io::Write::write_all(
                &mut file,
                format!("{pid}\n").as_bytes(),
            ))?;
            moved.insert(pid.to_owned());
        }
    }
    Ok(())
}

/// How many times `move_rest` reads the unit again for a process forked
/// while it moved the others.
const MOVE_ROUNDS: usize = 3;

/// The result of moving one process, where a process that ended is no error.
fn unless_ended(moved: io::Result<()>) -> io::Result<()> {
    match moved {
        Err(e) if e.raw_os_error() == Some(ESRCH) => Ok(()),
        other => other,
    }
}

/// The errno of a write to `cgroup.procs` that names a process that ended.
const ESRCH: i32 = 3;

/// The steps that let `unit_dir` hold console leaves, in their fixed order:
/// make the `daemon` leaf, move `pid` there, then the processes left in the
/// unit, then enable the controllers. The kernel refuses the controllers
/// while the unit itself holds a process.
pub fn prepare_steps(unit_dir: &Path, pid: u32) -> Vec<Step> {
    let leaf = unit_dir.join(DAEMON_LEAF);
    vec![
        Step::MakeDir(leaf.clone()),
        Step::Write {
            file: leaf.join(PROCS),
            text: format!("{pid}\n"),
        },
        Step::MoveRest {
            from: unit_dir.join(PROCS),
            to: leaf.join(PROCS),
        },
        Step::Write {
            file: unit_dir.join(SUBTREE_CONTROL),
            text: CONTROLLERS.to_owned(),
        },
    ]
}

/// Runs `steps` in order and stops at the first that fails; its error names its file.
pub fn apply(steps: &[Step]) -> anyhow::Result<()> {
    steps.iter().try_for_each(Step::run)
}

/// Puts `pid` in the leaf at `leaf_dir`; the launcher enters with its own pid.
pub fn enter(leaf_dir: &Path, pid: u32) -> io::Result<()> {
    fs::write(leaf_dir.join(PROCS), pid.to_string())
}

fn make_dir(dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        other => other,
    }
}

/// The cgroup leaf `console-<id>` of one console. A file that is missing or
/// cannot be read is an unknown fact.
#[derive(Debug)]
pub struct Leaf {
    dir: PathBuf,
}

impl Leaf {
    /// Makes the leaf of `console_id` under a prepared `unit_dir`.
    pub fn make(unit_dir: &Path, console_id: u64) -> anyhow::Result<Self> {
        let dir = unit_dir.join(format!("console-{console_id}"));
        make_dir(&dir).with_context(|| format!("make {}", dir.display()))?;
        Ok(Self { dir })
    }

    /// The leaf's directory, which the launcher enters.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The pids of the members alive now.
    pub fn members(&self) -> io::Result<Vec<u32>> {
        let text = fs::read_to_string(self.dir.join(PROCS))?;
        Ok(text.lines().filter_map(|l| l.trim().parse().ok()).collect())
    }

    /// Whether the leaf holds a process, from `cgroup.events`.
    pub fn populated(&self) -> Option<bool> {
        Some(key_value(&self.read("cgroup.events")?, "populated")? != 0)
    }

    /// CPU of every process that was ever a member, and the memory charged now.
    /// I/O and commit are unknown: no controller gives them here.
    pub fn totals(&self) -> Totals {
        let usage_us = self
            .read("cpu.stat")
            .and_then(|text| key_value(&text, "usage_usec"));
        Totals {
            cpu_ms: usage_us.map(|us| us / 1000),
            io_bytes: None,
            memory: self
                .read("memory.current")
                .and_then(|text| text.trim().parse().ok()),
            commit: None,
        }
    }

    /// Ends every member now.
    pub fn end(&self) -> io::Result<()> {
        fs::write(self.dir.join("cgroup.kill"), "1")
    }

    /// Removes the leaf; the kernel refuses while it holds a process.
    pub fn remove(&self) -> io::Result<()> {
        fs::remove_dir(&self.dir)
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.dir.join(name)).ok()
    }
}

impl Drop for Leaf {
    /// Removes the empty folder, so closed consoles do not pile up in the unit.
    fn drop(&mut self) {
        let deadline = Instant::now() + EMPTY_WAIT;
        while self.populated() == Some(true) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        match self.remove() {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(error = %e, dir = %self.dir.display(), "removing a cgroup leaf");
            }
        }
    }
}

/// The number after `key` in a flat-keyed cgroup file (`key value` lines).
fn key_value(text: &str, key: &str) -> Option<u64> {
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(name, _)| *name == key)
        .and_then(|(_, value)| value.trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn the_cgroup_steps_run_in_the_fixed_order() {
        let unit = Path::new("/sys/fs/cgroup/ralphy.service");
        let leaf = unit.join("daemon");
        assert_eq!(
            prepare_steps(unit, 42),
            vec![
                Step::MakeDir(leaf.clone()),
                Step::Write {
                    file: leaf.join("cgroup.procs"),
                    text: "42\n".to_owned()
                },
                Step::MoveRest {
                    from: unit.join("cgroup.procs"),
                    to: leaf.join("cgroup.procs")
                },
                Step::Write {
                    file: unit.join("cgroup.subtree_control"),
                    text: "+memory +pids".to_owned()
                },
            ]
        );
    }

    #[test]
    fn prepare_writes_the_pid_then_the_controllers() {
        let unit = unit();
        fs::write(unit.path().join("cgroup.procs"), "").unwrap();
        apply(&prepare_steps(unit.path(), 4242)).unwrap();
        let procs = fs::read_to_string(unit.path().join("daemon/cgroup.procs")).unwrap();
        assert_eq!(procs, "4242\n");
        let control = fs::read_to_string(unit.path().join("cgroup.subtree_control")).unwrap();
        assert_eq!(control, "+memory +pids");
        // A second run, as after a restart, keeps the leaf.
        apply(&prepare_steps(unit.path(), 4243)).unwrap();
    }

    #[test]
    fn prepare_moves_the_processes_left_in_the_unit() {
        let unit = unit();
        fs::write(unit.path().join("cgroup.procs"), "100\n200\n").unwrap();
        apply(&prepare_steps(unit.path(), 4242)).unwrap();
        let procs = fs::read_to_string(unit.path().join("daemon/cgroup.procs")).unwrap();
        assert_eq!(procs, "4242\n100\n200\n");
    }

    #[test]
    fn moving_a_process_that_ended_is_no_error_and_another_failure_is() {
        let ended = io::Error::from_raw_os_error(ESRCH);
        let refused = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(unless_ended(Err(ended)).is_ok());
        assert!(unless_ended(Err(refused)).is_err());
        assert!(unless_ended(Ok(())).is_ok());
    }

    #[test]
    fn a_failed_cgroup_step_names_its_file() {
        let unit = unit();
        let procs = unit.path().join("daemon/cgroup.procs");
        fs::create_dir_all(&procs).unwrap();
        let error = apply(&prepare_steps(unit.path(), 7)).unwrap_err();
        assert!(format!("{error:#}").contains("cgroup.procs"), "{error:#}");
        assert!(
            !unit.path().join("cgroup.subtree_control").exists(),
            "the steps after the failed one did not run"
        );
    }

    #[test]
    fn a_leaf_reads_cpu_and_memory_from_its_files() {
        let unit = unit();
        let leaf = Leaf::make(unit.path(), 3).unwrap();
        let cpu = "usage_usec 123456\nuser_usec 100000\nsystem_usec 23456\n";
        fs::write(leaf.dir().join("cpu.stat"), cpu).unwrap();
        fs::write(leaf.dir().join("memory.current"), "8192\n").unwrap();
        let totals = leaf.totals();
        assert_eq!(totals.cpu_ms, Some(123));
        assert_eq!(totals.memory, Some(8192));
    }

    #[test]
    fn a_missing_cgroup_file_reads_as_unknown() {
        let unit = unit();
        let leaf = Leaf::make(unit.path(), 4).unwrap();
        fs::write(leaf.dir().join("cpu.stat"), "usage_usec 2000\n").unwrap();
        let totals = leaf.totals();
        assert_eq!(totals.memory, None);
        assert_eq!(totals.cpu_ms, Some(2));
        assert_eq!(leaf.populated(), None);
    }

    #[test]
    fn ending_a_leaf_writes_cgroup_kill() {
        let unit = unit();
        let leaf = Leaf::make(unit.path(), 5).unwrap();
        leaf.end().unwrap();
        assert_eq!(
            fs::read_to_string(leaf.dir().join("cgroup.kill")).unwrap(),
            "1"
        );
    }

    #[test]
    fn a_leaf_lists_its_members_and_whether_it_is_populated() {
        let unit = unit();
        let leaf = Leaf::make(unit.path(), 6).unwrap();
        enter(leaf.dir(), 101).unwrap();
        assert_eq!(leaf.members().unwrap(), vec![101]);
        fs::write(leaf.dir().join("cgroup.events"), "populated 1\nfrozen 0\n").unwrap();
        assert_eq!(leaf.populated(), Some(true));
        assert!(leaf.dir().ends_with("console-6"));
    }

    #[test]
    fn a_dropped_empty_leaf_removes_its_folder() {
        let unit = unit();
        let dir = Leaf::make(unit.path(), 8).unwrap().dir().to_path_buf();
        assert!(!dir.exists());
    }

    #[test]
    fn unit_dir_follows_the_self_cgroup_line() {
        let root = Path::new("/sys/fs/cgroup");
        let unit = root
            .join("user.slice")
            .join("user-1000.slice")
            .join("user@1000.service")
            .join("app.slice")
            .join("ralphy.service");
        let path = "/user.slice/user-1000.slice/user@1000.service/app.slice/ralphy.service";
        assert_eq!(unit_dir(&format!("0::{path}\n"), root), Some(unit.clone()));
        let moved = format!("0::{path}/daemon\n");
        assert_eq!(unit_dir(&moved, root), Some(unit));
        assert_eq!(unit_dir("0::/\n", root), None);
        assert_eq!(unit_dir("1:name=systemd:/x\n", root), None);
    }
}
