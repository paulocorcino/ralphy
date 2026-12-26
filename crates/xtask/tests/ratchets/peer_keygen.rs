//! One owner of `ssh-keygen` for the peer key (ADR-0110 D3): only
//! `ralphy-daemon::peer::key` makes, encrypts or opens a key file with it. The
//! other callers only look up a host key in `known_hosts`.

use super::*;
use crate::production_cut::production;

const OWNER: [&str; 2] = [
    "crates/ralphy-daemon/src/peer/key.rs",
    "crates/ralphy-daemon/src/peer/key/",
];

/// The files outside the owner that run `ssh-keygen`, for `known_hosts`.
const KNOWN_HOSTS: [&str; 2] = [
    "crates/ralphy-cli/src/host.rs",
    "crates/ralphy-cli/src/host/known.rs",
];

/// Why the production part of `text`, in the file `rel`, breaks the rule.
fn breaks(rel: &str, text: &str) -> Vec<String> {
    let runs = Regex::new(r#"\bssh_keygen\b|"ssh-keygen|\bkeygen: &Path\b"#).expect("a pattern");
    let on_a_key = Regex::new(r#""-[tpyNPc]"|peer_ed25519|\bKEY_FILE\b"#).expect("a pattern");
    let code: String = production(text)
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| [line, "\n"])
        .collect();
    if OWNER.iter().any(|owner| rel.starts_with(owner)) || !runs.is_match(&code) {
        return Vec::new();
    }
    if !KNOWN_HOSTS.contains(&rel) {
        return vec![format!("{rel}: runs ssh-keygen")];
    }
    on_a_key
        .find_iter(&code)
        .map(|found| format!("{rel}: {}", found.as_str()))
        .collect()
}

#[test]
fn only_the_key_module_runs_ssh_keygen_on_the_peer_key() {
    let root = workspace_root();
    for file in OWNER[..1].iter().chain(&KNOWN_HOSTS) {
        assert!(root.join(file).is_file(), "{file} moved: update this list");
    }
    let sources = process_walk::production_sources(&root);
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(rel, path)| breaks(rel, &read(path)))
        .collect();
    assert!(
        found.is_empty(),
        "call `ralphy_daemon::peer::key` to make or change the peer key:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_keygen_scan_sees_a_new_caller_and_a_key_option() {
    let caller = "fn a() { let p = ssh_keygen(&ssh); }\n";
    let by_name = "fn a() { Command::new(\"ssh-keygen\"); }\n// ssh_keygen\n";
    let changes = "fn a(keygen: &Path) { run(keygen, &[\"-p\", \"-f\", file]); }\n";
    let looks_up = "fn a(keygen: &Path) { run(keygen, &[\"-F\", name, \"-f\", file]); }\n";
    let known = KNOWN_HOSTS[1];
    assert_eq!(breaks("crates/x/src/a.rs", caller).len(), 1);
    assert_eq!(breaks("crates/x/src/a.rs", by_name).len(), 1);
    assert_eq!(breaks("crates/x/src/a.rs", "// ssh_keygen(\n"), [""; 0]);
    assert_eq!(breaks(known, changes), [format!("{known}: \"-p\"")]);
    assert_eq!(breaks(known, looks_up), [""; 0]);
    assert_eq!(
        breaks("crates/ralphy-daemon/src/peer/key/keygen.rs", changes),
        [""; 0]
    );
}
