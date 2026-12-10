//! The crate graph keeps the edges that the architecture decides: core names
//! no vendor crate (ADR-0002), no adapter depends on another adapter, and
//! `ralphy-pricing` and `ralphy-release` are leaf crates (ADR-0056 §4), and so
//! is `ralphy-git-read` (ADR-0069 D1) and `ralphy-telegram` (ADR-0085 D14). So is
//! `ralphy-time`, the one crate the pricing and release leaves may use, and so is
//! `ralphy-tray` (ADR-0097 D1). The daemon links neither core nor a vendor crate
//! (ADR-0032 §10), nor the tray. The graph
//! comes from `cargo metadata`, so every dependency kind counts: a dev-dependency
//! on an adapter breaks the rule in core's tests too.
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
    ];
    let core = "ralphy-core depends on no adapter and not on ralphy-adapter-support";
    let leaf = "ralphy-pricing and ralphy-release are leaf crates";
    let daemon = "ralphy-daemon links no vendor crate and does not import ralphy-core";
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
        ]
    );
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
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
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
