//! Only the sealing module names the files of the sealed secrets (ADR-0109 D2, D3).

use super::*;

#[path = "../../../xtask/tests/common/production_cut.rs"]
mod production_cut;

/// A place that may name one of the files, and why it does not open it.
const EXCEPTIONS: [(&str, &str); 1] = [
    // The list of what a store holds: `uninstall` only asks whether the file exists.
    ("ralphy-cli/src/uninstall/purge.rs", "daemon-token"),
];

/// The part of `source` before its inline test module, with no comment line.
fn production_code(source: &str) -> String {
    let lines = production_cut::production(source)
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"));
    lines.collect::<Vec<_>>().join("\n")
}

/// Whether a string literal of `code` is `name`, or a path that ends in it.
fn names_the_file(code: &str, name: &str) -> bool {
    ["\"", "/", "}", "\\\\"]
        .iter()
        .any(|before| code.contains(&format!("{before}{name}\"")))
}

fn is_test_file(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("tests.rs") || path.contains("_test_child")
}

/// Every Rust source file below `folder`.
fn sources_in(folder: &Path, found: &mut Vec<PathBuf>) {
    for item in std::fs::read_dir(folder).expect("a source folder") {
        let path = item.expect("an entry of a source folder").path();
        if path.is_dir() {
            sources_in(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// `<path from crates/>: <name>` for each production file that names a sealed file.
fn named_outside() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let crates = crates.expect("the crates folder");
    let mut sources = Vec::new();
    for item in std::fs::read_dir(crates).expect("the crates folder") {
        let src = item.expect("a crate").path().join("src");
        if src.is_dir() {
            sources_in(&src, &mut sources);
        }
    }
    let names = sealed::file_names();
    let mut found = Vec::new();
    for source in sources {
        let path = source.strip_prefix(crates).expect("a file of a crate");
        let path = path.to_string_lossy().replace('\\', "/");
        if path.starts_with("ralphy-daemon/src/sealed") || is_test_file(&path) {
            continue;
        }
        let text = std::fs::read_to_string(&source).expect("a source file");
        let code = production_code(&text);
        let in_code = names.iter().filter(|name| names_the_file(&code, name));
        found.extend(in_code.map(|name| (path.clone(), name.clone())));
    }
    found
}

#[test]
fn the_code_after_a_test_item_is_read() {
    let source = "#[cfg(test)]\nmod tests;\n#[cfg(test)]\nstatic LOCK: () = ();\n\
                  let a = \"a.tokens\";\n// \"b.tokens\"\n\
                  #[cfg(test)]\nmod inline {\n    let c = \"c.tokens\";\n}\n";
    let code = production_code(source);
    let named = |name| names_the_file(&code, name);
    let found = ["a.tokens", "b.tokens", "c.tokens"].map(named);
    assert_eq!(found, [true, false, false], "{code}");
}

#[test]
fn only_sealed_names_the_sealed_files() {
    let names = sealed::file_names();
    for name in [
        "daemon-token",
        "events.tokens",
        ".identity",
        ".token",
        ".passphrase",
    ] {
        assert!(
            names.iter().any(|n| n == name),
            "{name} is not in {names:?}"
        );
    }
    let allowed = EXCEPTIONS.map(|(path, name)| (path.to_owned(), name.to_owned()));
    assert_eq!(
        named_outside(),
        allowed,
        "a sealed file is read and written only through `crate::sealed`"
    );
}
