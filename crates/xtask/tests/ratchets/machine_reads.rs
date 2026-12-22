//! `ralphy-machine` spawns no process to read a fact, and reads no command
//! line and no environment of a process (ADR-0107 D5, D13). The scan reads the
//! text, comments too, so a doc line that names one of the words fails it.

use super::*;

/// A spawn, and the names through which each system gives a command line or
/// an environment.
const FORBIDDEN: &str =
    r"Command::new|\bcmdline\b|\benviron\b|KERN_PROCARGS2|ProcessCommandLineInformation";

/// `"<rel path>:<line>: <word>"` for each forbidden word under
/// `crates/ralphy-machine/src` of `root`.
fn machine_reads(root: &Path) -> Vec<String> {
    let forbidden = Regex::new(FORBIDDEN).expect("a fixed pattern");
    let mut files = Vec::new();
    skipped_tests::rust_sources(&root.join("crates/ralphy-machine/src"), &mut files);
    files.sort();
    let mut sites = Vec::new();
    for path in &files {
        for (index, line) in read(path).lines().enumerate() {
            for word in forbidden.find_iter(line) {
                let file = rust_coupling::rel_path(root, path);
                sites.push(format!("{file}:{}: {}", index + 1, word.as_str()));
            }
        }
    }
    sites
}

#[test]
fn the_machine_crate_spawns_nothing_and_reads_no_command_line() {
    let tree = tempfile::tempdir().expect("this test needs a temp dir");
    let src = tree.path().join("crates/ralphy-machine/src");
    std::fs::create_dir_all(src.join("sys")).expect("this test needs the src dir");
    let planted = [
        ("lib.rs", "let out = Command::new(\"top\").output();\n"),
        ("sys/linux.rs", "let text = read(\"/proc/self/cmdline\");\n"),
        ("cpu.rs", "// the environment of the machine is not read\n"),
    ];
    for (file, text) in planted {
        std::fs::write(src.join(file), text).expect("this test needs the file");
    }
    assert_eq!(
        machine_reads(tree.path()),
        vec![
            "crates/ralphy-machine/src/lib.rs:1: Command::new".to_owned(),
            "crates/ralphy-machine/src/sys/linux.rs:1: cmdline".to_owned(),
        ]
    );

    let root = workspace_root();
    assert!(
        root.join("crates/ralphy-machine/src/lib.rs").is_file(),
        "expected the ralphy-machine crate under {}",
        root.display()
    );
    let sites = machine_reads(&root);
    assert!(
        sites.is_empty(),
        "ralphy-machine reads each fact with a native call, and never a command line or an \
         environment:\n{}",
        sites.join("\n")
    );
}
