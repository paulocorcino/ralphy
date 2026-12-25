//! The process table ratchets (ADR-0107 D3). Only the `process` module of
//! `ralphy-proc-util` walks the table, so a pid and a start time mean one
//! thing everywhere; production code of `crates/*/src` is read, tests are
//! not. And no command line or environment of a process is read where the
//! machine facts are read (program invariant of #1449).

use super::*;
use crate::production_cut::production;

/// The calls and paths that list every process of the system. The `/proc`
/// root is matched with its quotes, so `"/proc/self/..."` is no walk, and
/// `NtQuerySystemInformation` by its process classes, so a CPU read is no walk.
const WALKS: [&str; 9] = [
    "CreateToolhelp32Snapshot",
    "SystemProcessInformation",
    "SystemExtendedProcessInformation",
    "SystemFullProcessInformation",
    "EnumProcesses",
    "WTSEnumerateProcesses",
    "\"/proc\"",
    "proc_listpids",
    "proc_listallpids",
];

/// The owner of the walk: `process.rs` and the files under `process/`.
const PROCESS_MODULE: [&str; 2] = [
    "crates/ralphy-proc-util/src/process.rs",
    "crates/ralphy-proc-util/src/process/",
];

/// The words that read the command line or the environment of a process.
const COMMAND_LINE: [&str; 4] = [
    "cmdline",
    "environ",
    "KERN_PROCARGS2",
    "ProcessCommandLineInformation",
];

/// The sources that read facts of other processes: the `process` module and
/// the machine crate, which may not exist yet.
const FACT_READERS: [&str; 3] = [
    "crates/ralphy-proc-util/src/process.rs",
    "crates/ralphy-proc-util/src/process",
    "crates/ralphy-machine/src",
];

/// The walks in the production part of `text`.
fn walks(text: &str) -> Vec<&'static str> {
    let code = production(text);
    WALKS
        .into_iter()
        .filter(|walk| code.contains(walk))
        .collect()
}

/// The command line and environment words in `text`, each as a whole word.
fn command_line_words(text: &str) -> Vec<&'static str> {
    COMMAND_LINE
        .into_iter()
        .filter(|word| {
            Regex::new(&format!(r"\b{word}\b"))
                .expect("a fixed pattern")
                .is_match(text)
        })
        .collect()
}

/// The production `.rs` files under `crates/*/src`, relative to the root:
/// a `tests` directory, a `tests.rs` or `*_tests.rs` file and a test child
/// are test code.
pub(crate) fn production_sources(root: &Path) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    rust_coupling::collect_all(&root.join("crates"), &mut files);
    files
        .into_iter()
        .map(|path| (rust_coupling::rel_path(root, &path), path))
        .filter(|(rel, _)| {
            let in_src = rel.split('/').nth(2) == Some("src");
            let test_dir = rel.split('/').any(|part| part == "tests");
            let name = rel.rsplit('/').next().unwrap_or("");
            let test_file = name == "tests.rs"
                || name.ends_with("_tests.rs")
                || name.ends_with("_test_child.rs");
            let rust = Path::new(rel).extension().is_some_and(|ext| ext == "rs");
            in_src && rust && !test_dir && !test_file
        })
        .collect()
}

#[test]
fn the_process_table_is_walked_only_in_the_process_module() {
    let root = workspace_root();
    let sources = production_sources(&root);
    assert!(sources.len() > 100, "found {} sources", sources.len());
    let found: Vec<String> = sources
        .iter()
        .filter(|(rel, _)| !PROCESS_MODULE.iter().any(|owner| rel.starts_with(owner)))
        .flat_map(|(rel, path)| {
            walks(&read(path))
                .into_iter()
                .map(move |walk| format!("{rel}: {walk}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "read the process table through `ralphy_proc_util::process::table`:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_walk_scan_sees_toolhelp_and_a_proc_walk() {
    let planted = "fn a() { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0); }\n\
                   fn b() { let root = Path::new(\"/proc\"); read_dir(root)?; }\n\
                   fn c() { WTSEnumerateProcessesW(server, 0, 1, &mut info, &mut n); }\n\
                   fn e() { NtQuerySystemInformation(SystemProcessInformation, p, n, &mut r); }\n\
                   fn g() { NtQuerySystemInformation(SystemExtendedProcessInformation, p, n); }\n\
                   fn h() { NtQuerySystemInformation(SystemFullProcessInformation, p, n); }\n\
                   #[cfg(test)]\n\
                   mod tests {\n\
                   fn t() { libc::proc_listallpids(buf, len); }\n\
                   }\n";
    assert_eq!(
        walks(planted),
        [
            "CreateToolhelp32Snapshot",
            "SystemProcessInformation",
            "SystemExtendedProcessInformation",
            "SystemFullProcessInformation",
            "WTSEnumerateProcesses",
            "\"/proc\""
        ]
    );
    let own = "fn d() { fs::read(\"/proc/self/status\"); fs::read(\"/proc/version\"); }\n\
               fn f() { NtQuerySystemInformation(SystemProcessorPerformanceInformation, p); }\n";
    assert_eq!(walks(own), [""; 0]);
}

#[test]
fn no_command_line_or_environment_is_read() {
    let root = workspace_root();
    assert!(
        root.join(FACT_READERS[0]).is_file(),
        "the process module moved: update FACT_READERS"
    );
    let mut files = Vec::new();
    for reader in FACT_READERS {
        let path = root.join(reader);
        if path.is_dir() {
            rust_coupling::collect_all(&path, &mut files);
        } else if path.is_file() {
            files.push(path);
        }
    }
    let found: Vec<String> = files
        .iter()
        .flat_map(|path| {
            let rel = rust_coupling::rel_path(&root, path);
            command_line_words(&read(path))
                .into_iter()
                .map(move |word| format!("{rel}: {word}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "the command line and the environment of a process are not read:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_command_line_scan_sees_each_word() {
    let planted = "let a = fs::read(dir.join(\"cmdline\"));\n\
                   let b = fs::read(dir.join(\"environ\"));\n\
                   let c = [CTL_KERN, KERN_PROCARGS2, pid];\n\
                   NtQueryInformationProcess(h, ProcessCommandLineInformation, p, n, r);\n";
    assert_eq!(command_line_words(planted), COMMAND_LINE);
    assert_eq!(command_line_words("the environment of a shell\n"), [""; 0]);
}
