//! Only `ralphy-containers` names the program of a container engine (ADR-0105
//! D4). The scan reads the string literals of production code, so it also sees
//! an argv that a console gets, which the spawn ratchet does not.

use super::*;
use crate::process_walk::production_sources;
use crate::production_cut::production;

const ENGINE_PROGRAMS: [&str; 5] = [
    "\"docker\"",
    "\"docker.exe\"",
    "\"podman\"",
    "\"wslc\"",
    "\"wslc.exe\"",
];

const OWNER: &str = "crates/ralphy-containers/src/";

/// The files that hold such a name and reach no engine: the environment probe
/// reports the installed version, and the other two hold labels.
const EXCEPTIONS: [&str; 3] = [
    "crates/ralphy-core/src/environment.rs",
    "crates/ralphy-machine/src/cgroup.rs",
    "crates/ralphy-machine/src/ports/system.rs",
];

/// `file: name` for each engine program in the production code under `root`,
/// outside its owner.
fn sites(root: &Path) -> Vec<(String, &'static str)> {
    let sources = production_sources(root).into_iter();
    let others = sources.filter(|(rel, _)| !rel.starts_with(OWNER));
    others
        .flat_map(|(rel, path)| {
            let text = read(&path);
            let code = production(&text);
            let named = ENGINE_PROGRAMS
                .into_iter()
                .filter(|name| code.contains(name));
            let named: Vec<_> = named.collect();
            named.into_iter().map(move |name| (rel.clone(), name))
        })
        .collect()
}

#[test]
fn engine_programs_are_named_by_the_containers_crate_only() {
    let tree = tempfile::tempdir().expect("this test needs a temp dir");
    let spawn = "fn a() { Command::new(\"wslc.exe\"); }\n";
    let in_a_test = "fn a() {}\n#[cfg(test)]\nmod tests {\n    const A: &str = \"docker\";\n}\n";
    for (rel, text) in [
        ("crates/ralphy-daemon/src/shell.rs", spawn),
        ("crates/ralphy-daemon/src/other.rs", in_a_test),
        ("crates/ralphy-containers/src/tunnel.rs", spawn),
    ] {
        let path = tree.path().join(rel);
        std::fs::create_dir_all(path.parent().expect("each file has a folder"))
            .expect("this test needs the folder");
        std::fs::write(path, text).expect("this test needs the file");
    }
    let planted = (
        "crates/ralphy-daemon/src/shell.rs".to_owned(),
        "\"wslc.exe\"",
    );
    assert_eq!(sites(tree.path()), [planted]);

    let found = sites(&workspace_root());
    let outside: Vec<_> = found
        .iter()
        .filter(|(rel, _)| !EXCEPTIONS.contains(&rel.as_str()))
        .collect();
    assert!(
        outside.is_empty(),
        "reach a container engine through `ralphy-containers`, which owns its programs: \
         {outside:?}"
    );
    for exception in EXCEPTIONS {
        assert!(
            found.iter().any(|(rel, _)| rel == exception),
            "{exception} names no engine program now: remove it from EXCEPTIONS"
        );
    }
}
