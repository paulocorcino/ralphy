//! The crate graph keeps the edges that the architecture decides: core names
//! no vendor crate (ADR-0002), no adapter depends on another adapter, and
//! `ralphy-pricing` and `ralphy-release` are leaf crates (ADR-0056 §4), and so
//! is `ralphy-git-read` (ADR-0069 D1) and `ralphy-telegram` (ADR-0085 D14). So is
//! `ralphy-time`, the one crate the pricing and release leaves may use, and so is
//! `ralphy-tray` (ADR-0097 D1). The daemon links neither core nor a vendor crate
//! (ADR-0032 §10), nor the tray. `ralphy-cloud-storage` is a leaf, and only the
//! CLI links a `ralphy-storage-*` adapter (ADR-0103 D2). `ralphy-machine` may use
//! only `ralphy-proc-util`, and only the daemon depends on it (ADR-0107 D2).
//! `ralphy-containers` may use only `ralphy-proc-util`, and no other package of the
//! full graph depends on `bollard` (ADR-0105 D1). The graph
//! comes from `cargo metadata`, so every dependency kind counts: a dev-dependency
//! on an adapter breaks the rule in core's tests too. `windows-sys` is pinned
//! once, in the workspace root, and every crate inherits that pin.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

#[test]
fn core_and_adapters_keep_their_dependency_edges() {
    let graph = workspace_graph();
    assert!(
        graph.iter().any(|(name, _)| name == "ralphy-core") && graph.len() >= 10,
        "expected the workspace packages in cargo metadata, found {:?}",
        graph.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    assert!(
        graph
            .iter()
            .any(|(name, deps)| name == "ralphy-cli" && deps.iter().any(|d| d == "ralphy-core")),
        "the graph lost the known edge ralphy-cli -> ralphy-core: {graph:?}"
    );
    assert!(
        graph.iter().any(|(name, _)| name == "ralphy-telegram"),
        "the graph lost ralphy-telegram, so its leaf rule checks nothing: {graph:?}"
    );
    assert!(
        graph.iter().any(|(name, _)| name == "ralphy-tray"),
        "the graph lost ralphy-tray, so its two rules check nothing: {graph:?}"
    );
    assert!(
        graph.iter().any(|(name, _)| name == "ralphy-machine"),
        "the graph lost ralphy-machine, so its two rules check nothing: {graph:?}"
    );
    assert!(
        graph.iter().any(|(name, _)| name == "ralphy-containers"),
        "the graph lost ralphy-containers, so its leaf rule checks nothing: {graph:?}"
    );
    let edges = forbidden_edges(&graph);
    assert!(
        edges.is_empty(),
        "crate dependencies that break the map in docs/ARCHITECTURE.md §5:\n{}",
        edges.join("\n")
    );
}

#[test]
fn each_forbidden_edge_is_reported() {
    let graph = vec![
        node(
            "ralphy-core",
            &["ralphy-adapter-support", "ralphy-agent-claude"],
        ),
        node(
            "ralphy-agent-codex",
            &["ralphy-agent-claude", "ralphy-core"],
        ),
        node("ralphy-release", &["ralphy-proc-util", "ralphy-time"]),
        node("ralphy-pricing", &["ralphy-core"]),
        node("ralphy-cli", &["ralphy-agent-claude", "ralphy-core"]),
        node(
            "ralphy-daemon",
            &[
                "ralphy-adapter-support",
                "ralphy-core",
                "ralphy-proc-util",
                "ralphy-tray",
            ],
        ),
        node("ralphy-git-read", &["ralphy-proc-util"]),
        node("ralphy-telegram", &["ralphy-core"]),
        node("ralphy-wording", &["ralphy-core"]),
        node("ralphy-time", &["ralphy-core"]),
        node("ralphy-tray", &["ralphy-cli"]),
        node("ralphy-cloud-storage", &["ralphy-time"]),
        node("ralphy-daemon", &["ralphy-storage-x"]),
        node(
            "ralphy-storage-x",
            &["ralphy-cloud-storage", "ralphy-storage-y"],
        ),
        node("ralphy-cli", &["ralphy-storage-x"]),
        node("ralphy-machine", &["ralphy-proc-util", "ralphy-time"]),
        node("ralphy-daemon", &["ralphy-machine"]),
        node("ralphy-cli", &["ralphy-machine"]),
        node("ralphy-containers", &["ralphy-proc-util", "ralphy-core"]),
    ];
    let core = "ralphy-core depends on no adapter and not on ralphy-adapter-support";
    let leaf = "ralphy-pricing and ralphy-release are leaf crates";
    let daemon = "ralphy-daemon links no vendor crate and does not import ralphy-core";
    let machine = "only ralphy-daemon depends on ralphy-machine";
    assert_eq!(
        forbidden_edges(&graph),
        vec![
            format!("ralphy-core -> ralphy-adapter-support: {core}"),
            format!("ralphy-core -> ralphy-agent-claude: {core}"),
            "ralphy-agent-codex -> ralphy-agent-claude: no adapter depends on another adapter"
                .to_owned(),
            format!("ralphy-release -> ralphy-proc-util: {leaf}"),
            format!("ralphy-pricing -> ralphy-core: {leaf}"),
            format!("ralphy-daemon -> ralphy-adapter-support: {daemon}"),
            format!("ralphy-daemon -> ralphy-core: {daemon}"),
            "ralphy-daemon -> ralphy-tray: ralphy-daemon does not depend on ralphy-tray".to_owned(),
            "ralphy-git-read -> ralphy-proc-util: ralphy-git-read is a leaf crate".to_owned(),
            "ralphy-telegram -> ralphy-core: ralphy-telegram is a leaf crate".to_owned(),
            "ralphy-wording -> ralphy-core: ralphy-wording is a leaf crate".to_owned(),
            "ralphy-time -> ralphy-core: ralphy-time is a leaf crate".to_owned(),
            "ralphy-tray -> ralphy-cli: ralphy-tray is a leaf crate".to_owned(),
            "ralphy-cloud-storage -> ralphy-time: ralphy-cloud-storage is a leaf crate".to_owned(),
            "ralphy-daemon -> ralphy-storage-x: only ralphy-cli links a storage adapter".to_owned(),
            "ralphy-storage-x -> ralphy-storage-y: no storage adapter depends on another"
                .to_owned(),
            "ralphy-machine -> ralphy-time: ralphy-machine may use only ralphy-proc-util"
                .to_owned(),
            format!("ralphy-cli -> ralphy-machine: {machine}"),
            "ralphy-containers -> ralphy-core: ralphy-containers may use only ralphy-proc-util"
                .to_owned(),
        ]
    );
}

#[test]
fn only_the_containers_crate_depends_on_bollard() {
    let planted = [
        node("ralphy-containers", &["bollard"]),
        node("bollard", &["bollard-stubs"]),
        node("some-docker-helper", &["bollard"]),
        node("ralphy-daemon", &["ralphy-containers"]),
    ];
    assert_eq!(
        dependents(&planted, "bollard"),
        ["ralphy-containers", "some-docker-helper"]
    );
    // The full graph: a crate from outside could bring `bollard` in too.
    let graph = package_graph(&["--locked"]);
    assert_eq!(
        dependents(&graph, "bollard"),
        ["ralphy-containers"],
        "ralphy-containers owns the container engines: call it, not `bollard`"
    );
}

/// The packages of `graph` that depend on `name`.
fn dependents<'a>(graph: &'a [(String, Vec<String>)], name: &str) -> Vec<&'a str> {
    let with = graph
        .iter()
        .filter(|(_, deps)| deps.iter().any(|d| d == name));
    with.map(|(package, _)| package.as_str()).collect()
}

#[test]
fn only_the_storage_adapter_names_a_google_url() {
    let tree = tempfile::tempdir().expect("this test needs a temp dir");
    for (crate_dir, text) in [
        (
            "ralphy-daemon",
            "const API: &str = \"https://www.googleapis.com/drive/v3\";",
        ),
        (
            "ralphy-storage-gdrive",
            "const API: &str = \"https://www.googleapis.com/drive/v3\";",
        ),
        ("ralphy-core", "const NONE: &str = \"\";"),
    ] {
        let src = tree.path().join("crates").join(crate_dir).join("src");
        std::fs::create_dir_all(&src).expect("this test needs the src dir");
        std::fs::write(src.join("lib.rs"), text).expect("this test needs the file");
    }
    let planted = google_url_sites(tree.path());
    assert_eq!(
        planted.len(),
        1,
        "expected only the daemon file: {planted:?}"
    );
    assert!(planted[0].contains("ralphy-daemon"), "{planted:?}");
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sites = google_url_sites(&workspace);
    assert!(
        sites.is_empty(),
        "a Google URL outside ralphy-storage-gdrive:\n{sites:?}"
    );
}

/// Every file under `crates/*/src` that names the Google API host, outside the
/// Google Drive storage adapter.
fn google_url_sites(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let crates = std::fs::read_dir(root.join("crates")).expect("the root has a crates dir");
    for entry in crates.flatten() {
        if entry.file_name() == "ralphy-storage-gdrive" {
            continue;
        }
        collect_google_sites(&entry.path().join("src"), &mut out);
    }
    out
}

fn collect_google_sites(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_google_sites(&path, out);
        } else if std::fs::read(&path)
            .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("googleapis.com"))
        {
            out.push(path.display().to_string());
        }
    }
}

/// The graph keeps only workspace edges, so this reads every dependency of the crate.
#[test]
fn wording_depends_only_on_serde() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .map_err(|e| format!("running cargo metadata: {e}"))
        .expect("this test needs the call to succeed");
    assert!(output.status.success(), "cargo metadata failed");
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("parsing cargo metadata: {e}"))
        .expect("this test needs the call to succeed");
    let package = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == "ralphy-wording")
        .expect("the workspace has the ralphy-wording package");
    let deps: BTreeSet<&str> = package["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["name"].as_str())
        .collect();
    assert_eq!(deps, BTreeSet::from(["serde", "serde_json"]));
}

#[test]
fn windows_sys_comes_from_the_workspace() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut pins = Vec::new();
    for entry in std::fs::read_dir(&crates).expect("this test needs the crates folder") {
        let manifest = entry
            .expect("this test needs each crate folder")
            .path()
            .join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&manifest).expect("this test needs each manifest");
        for (index, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("windows-sys") && !line.contains("workspace = true") {
                pins.push(format!(
                    "{}:{}: {}",
                    manifest.display(),
                    index + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        pins.is_empty(),
        "windows-sys is pinned once, in the workspace root; these lines pin it again:\n{}",
        pins.join("\n")
    );
}

fn node(name: &str, deps: &[&str]) -> (String, Vec<String>) {
    (
        name.to_owned(),
        deps.iter().map(ToString::to_string).collect(),
    )
}

/// Each `(package, internal dependency)` pair that a rule forbids, as
/// `"<from> -> <to>: <rule>"`.
fn forbidden_edges(graph: &[(String, Vec<String>)]) -> Vec<String> {
    let is_adapter = |name: &str| name.starts_with("ralphy-agent-");
    let is_storage = |name: &str| name.starts_with("ralphy-storage-");
    let mut out = Vec::new();
    for (from, deps) in graph {
        for to in deps {
            let rule = if from == "ralphy-core"
                && (is_adapter(to) || to == "ralphy-adapter-support")
            {
                Some("ralphy-core depends on no adapter and not on ralphy-adapter-support")
            } else if from == "ralphy-daemon"
                && (to == "ralphy-core" || to == "ralphy-adapter-support" || is_adapter(to))
            {
                Some("ralphy-daemon links no vendor crate and does not import ralphy-core")
            } else if from == "ralphy-daemon" && to == "ralphy-tray" {
                Some("ralphy-daemon does not depend on ralphy-tray")
            } else if is_storage(from) && is_storage(to) {
                Some("no storage adapter depends on another")
            } else if is_storage(to) && from != "ralphy-cli" {
                Some("only ralphy-cli links a storage adapter")
            } else if from == "ralphy-machine" && to != "ralphy-proc-util" {
                Some("ralphy-machine may use only ralphy-proc-util")
            } else if to == "ralphy-machine" && from != "ralphy-daemon" {
                Some("only ralphy-daemon depends on ralphy-machine")
            } else if from == "ralphy-containers" && to != "ralphy-proc-util" {
                Some("ralphy-containers may use only ralphy-proc-util")
            } else if is_adapter(from) && is_adapter(to) {
                Some("no adapter depends on another adapter")
            } else if (from == "ralphy-pricing" || from == "ralphy-release") && to != "ralphy-time"
            {
                Some("ralphy-pricing and ralphy-release are leaf crates")
            } else if from == "ralphy-git-read" {
                Some("ralphy-git-read is a leaf crate")
            } else if from == "ralphy-telegram" {
                Some("ralphy-telegram is a leaf crate")
            } else if from == "ralphy-wording" {
                Some("ralphy-wording is a leaf crate")
            } else if from == "ralphy-time" {
                Some("ralphy-time is a leaf crate")
            } else if from == "ralphy-cloud-storage" {
                Some("ralphy-cloud-storage is a leaf crate")
            } else if from == "ralphy-tray" {
                Some("ralphy-tray is a leaf crate")
            } else {
                None
            };
            if let Some(rule) = rule {
                out.push(format!("{from} -> {to}: {rule}"));
            }
        }
    }
    out
}

/// Every workspace package with the workspace packages it depends on.
fn workspace_graph() -> Vec<(String, Vec<String>)> {
    package_graph(&["--no-deps"])
}

/// Every package that `cargo metadata` lists, with those of them it depends on.
fn package_graph(flags: &[&str]) -> Vec<(String, Vec<String>)> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1"])
        .args(flags)
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .map_err(|e| format!("running cargo metadata: {e}"))
        .expect("this test needs the call to succeed");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("parsing cargo metadata: {e}"))
        .expect("this test needs the call to succeed");
    let packages = metadata["packages"]
        .as_array()
        .expect("cargo metadata always has a packages array");
    let names: BTreeSet<&str> = packages.iter().filter_map(|p| p["name"].as_str()).collect();
    packages
        .iter()
        .filter_map(|p| {
            let name = p["name"].as_str()?;
            let deps = p["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["name"].as_str())
                .filter(|d| names.contains(d))
                .map(str::to_owned)
                .collect();
            Some((name.to_owned(), deps))
        })
        .collect()
}
