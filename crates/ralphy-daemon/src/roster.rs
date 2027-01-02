//! The adapter roster: the daemon's own enumeration of launchable adapters,
//! served read-only so the workbench never keeps a second vendor list
//! (ADR-0040 Tier 4). Availability is a presence snapshot for this daemon's
//! environment, never a login probe or a launch gate.

use std::path::{Path, PathBuf};

use ralphy_proc_util::opencode::read_opencode_version;

use crate::dispatch::agent_flag;
use crate::session::Agent;

/// One launchable adapter as the console menu needs it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AgentRow {
    pub id: &'static str,
    pub label: &'static str,
    pub accelerator: &'static str,
    pub mark: Mark,
    pub available: bool,
    pub reason: Option<&'static str>,
    /// The daemon reads the plan quota of this agent.
    pub quota: bool,
    /// The installed version, for `OpenCode` only; absent when it is not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// The `Alt+Shift+<digit>` accelerator each adapter answers to. EXHAUSTIVE on
/// purpose: a new `Agent` variant does not compile until it is given a
/// digit, which is what makes "onboarding a vendor needs no frontend change"
/// enforced rather than hoped. No digit is free; `9` and `0` belong to the
/// frontend (`9` opens the console menu's command field, `0` is the plain
/// console), which are not vendor adapters and never enter this enumeration.
fn accelerator(a: Agent) -> &'static str {
    match a {
        Agent::Claude => "1",
        Agent::Codex => "2",
        Agent::OpenCode => "3",
        Agent::Kimi => "4",
        Agent::Copilot => "5",
        Agent::Grok => "6",
        Agent::Antigravity => "7",
    }
}

/// Whether the daemon reads the plan quota of an adapter. EXHAUSTIVE on
/// purpose, as `accelerator` is (ADR-0040 Tier 4, ADR-0098 D19).
fn has_quota(a: Agent) -> bool {
    match a {
        Agent::Claude | Agent::Codex | Agent::Copilot | Agent::Antigravity | Agent::Grok => true,
        Agent::OpenCode | Agent::Kimi => false,
    }
}

/// The agents whose plan quota the daemon reads.
pub(crate) fn quota_agents() -> Vec<Agent> {
    Agent::ALL.into_iter().filter(|&a| has_quota(a)).collect()
}

/// The picture the ADE draws for an adapter: a vendored logo or one letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Svg(&'static str),
    Monogram(&'static str),
}

/// Each adapter's mark. EXHAUSTIVE on purpose, as `accelerator` is: a new
/// `Agent` variant does not compile until it has one. The SVGs are Simple
/// Icons, Lobe Icons (MIT) for Codex and Grok Build, and Antigravity's own icon,
/// vendored with their hashes in `vendor/manifest.json` (ADR-0072); an adapter
/// with no logo gets a monogram.
fn mark(a: Agent) -> Mark {
    macro_rules! icon {
        ($slug:literal) => {
            Mark::Svg(include_str!(concat!(
                "../assets/ui/vendor/simple-icons/",
                $slug,
                ".svg"
            )))
        };
    }
    match a {
        Agent::Claude => icon!("claude"),
        Agent::Codex => Mark::Svg(include_str!("../assets/ui/vendor/lobehub-icons/codex.svg")),
        Agent::OpenCode => icon!("opencode"),
        Agent::Kimi => icon!("kimi"),
        Agent::Copilot => icon!("githubcopilot"),
        Agent::Grok => Mark::Svg(include_str!("../assets/ui/vendor/lobehub-icons/grok.svg")),
        Agent::Antigravity => Mark::Svg(include_str!(
            "../assets/ui/vendor/antigravity/antigravity.svg"
        )),
    }
}

/// The roster, ordered by accelerator digit ascending — the order the menu
/// renders. `id`/`label` reuse `agent_flag`, the same string the frontend
/// sends back as the `agent` of a console open.
pub fn roster() -> Vec<AgentRow> {
    roster_with(&Agent::locate_program)
}

pub fn roster_with(locator: &dyn Fn(Agent) -> Option<PathBuf>) -> Vec<AgentRow> {
    roster_with_versions(locator, &|program| {
        read_opencode_version(program).ok().map(|v| v.text)
    })
}

/// [`roster_with`] with the reader of the `OpenCode` version given. The reader
/// runs only for an available `OpenCode`.
pub fn roster_with_versions(
    locator: &dyn Fn(Agent) -> Option<PathBuf>,
    opencode_version: &dyn Fn(&Path) -> Option<String>,
) -> Vec<AgentRow> {
    let mut rows: Vec<AgentRow> = Agent::ALL
        .iter()
        .map(|&a| {
            let program = locator(a).filter(|path| !ralphy_proc_util::is_windows_mount_path(path));
            let available = program.is_some();
            let version = program
                .as_deref()
                .filter(|_| a == Agent::OpenCode)
                .and_then(opencode_version);
            AgentRow {
                id: agent_flag(a),
                label: agent_flag(a),
                accelerator: accelerator(a),
                mark: mark(a),
                available,
                reason: (!available).then_some("not installed here"),
                quota: has_quota(a),
                version,
            }
        })
        .collect();
    // Numeric, not lexicographic: a future two-digit accelerator would otherwise
    // sort "10" between "1" and "2". `Agent::ALL` is alphabetical, so the sort
    // is doing real work — it is not a no-op guarding a list already in order.
    rows.sort_by_key(|r| r.accelerator.parse::<u32>().unwrap_or(u32::MAX));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_roster_covers_every_launchable_agent() {
        let rows = roster();
        assert_eq!(
            rows.len(),
            Agent::ALL.len(),
            "the roster must serve exactly one row per launchable agent"
        );
        let served: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.id).collect();
        let expected: std::collections::BTreeSet<&str> =
            Agent::ALL.iter().map(|&a| agent_flag(a)).collect();
        assert_eq!(
            served, expected,
            "the roster's ids must equal Agent::ALL's flags — a vendor missing here is \
            invisible to the menu"
        );
        for row in &rows {
            assert_eq!(row.label, row.id, "label mirrors the flag");
        }
    }

    #[test]
    fn every_agent_has_a_mark() {
        for row in roster_with(&|_| None) {
            match (row.id, &row.mark) {
                (id, Mark::Svg(svg)) => assert!(svg.starts_with("<svg"), "{id}: {svg:?}"),
                (id, Mark::Monogram(letter)) => {
                    assert_eq!(letter.chars().count(), 1, "{id}: {letter:?}");
                }
            }
        }
    }

    #[test]
    fn the_roster_gives_antigravity_digit_7() {
        let rows = roster_with(&|_| None);
        let row = rows.iter().find(|r| r.id == "antigravity");
        assert_eq!(row.map(|r| r.accelerator), Some("7"), "{rows:?}");
    }

    #[test]
    fn accelerators_are_unique_and_stable() {
        let rows = roster();
        let digits: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.accelerator).collect();
        assert_eq!(
            digits.len(),
            rows.len(),
            "two adapters share an accelerator digit"
        );
        assert!(
            !digits.contains("0"),
            "digit 0 is the plain console's, never an adapter's"
        );
        // The digits operators already have in their fingers (issue #304): these
        // pairs are a compatibility contract, not an implementation detail.
        for (id, digit) in [
            ("claude", "1"),
            ("codex", "2"),
            ("opencode", "3"),
            ("kimi", "4"),
            ("copilot", "5"),
            ("grok", "6"),
            ("antigravity", "7"),
        ] {
            let row = rows
                .iter()
                .find(|r| r.id == id)
                .unwrap_or_else(|| panic!("{id} is missing from the roster"));
            assert_eq!(
                row.accelerator, digit,
                "{id}'s accelerator moved — muscle memory built on today's menu breaks"
            );
        }
        // Served in digit order, so the menu renders without re-sorting.
        let order: Vec<&str> = rows.iter().map(|r| r.accelerator).collect();
        assert_eq!(order, ["1", "2", "3", "4", "5", "6", "7"]);
    }

    #[test]
    fn the_roster_marks_the_agents_that_have_a_quota() {
        let marked: Vec<&str> = roster_with(&|_| None)
            .iter()
            .filter(|row| row.quota)
            .map(|row| row.id)
            .collect();
        assert_eq!(
            marked,
            ["claude", "codex", "copilot", "grok", "antigravity"]
        );
    }

    #[test]
    fn availability_is_computed_per_roster_with_the_injected_locator() {
        let calls = RefCell::new(Vec::new());
        let rows = roster_with(&|agent| {
            calls.borrow_mut().push(agent);
            (agent == Agent::Codex).then(|| PathBuf::from("/usr/local/bin/codex"))
        });
        assert_eq!(rows.len(), Agent::ALL.len());
        assert_eq!(*calls.borrow(), Agent::ALL);
        for row in rows {
            if row.id == "codex" {
                assert!(row.available);
                assert_eq!(row.reason, None);
            } else {
                assert!(!row.available);
                assert_eq!(row.reason, Some("not installed here"));
            }
        }
    }

    #[test]
    fn foreign_mount_candidates_are_unavailable() {
        let rows = roster_with(&|agent| {
            Some(if agent == Agent::OpenCode {
                PathBuf::from("/mnt/c/Users/x/AppData/Roaming/npm/opencode")
            } else {
                PathBuf::from("/usr/local/bin/vendor")
            })
        });
        let opencode = rows.iter().find(|row| row.id == "opencode").unwrap();
        assert!(!opencode.available);
        assert_eq!(opencode.reason, Some("not installed here"));
        assert!(rows
            .iter()
            .filter(|row| row.id != "opencode")
            .all(|row| row.available && row.reason.is_none()));
    }

    fn rows_with_version(version: &'static str) -> Vec<AgentRow> {
        roster_with_versions(&|_| Some(PathBuf::from("/usr/local/bin/vendor")), &|_| {
            Some(version.to_owned())
        })
    }

    #[test]
    fn the_opencode_row_carries_its_version() {
        let rows = rows_with_version("2.3.2");
        let opencode = rows.iter().find(|row| row.id == "opencode").unwrap();
        assert_eq!(opencode.version.as_deref(), Some("2.3.2"));
        let none = roster_with_versions(&|_| None, &|_| Some("2.3.2".to_owned()));
        assert!(none.iter().all(|row| row.version.is_none()), "{none:?}");
    }

    #[test]
    fn rows_without_a_version_send_no_version_key() {
        let rows = serde_json::to_value(rows_with_version("2.3.2")).unwrap();
        for row in rows.as_array().unwrap() {
            let has_key = row.get("version").is_some();
            assert_eq!(has_key, row["id"] == "opencode", "{row}");
        }
    }

    #[test]
    fn daemon_manifest_has_no_vendor_dependency() {
        let manifest: toml::Value = toml::from_str(include_str!("../Cargo.toml")).unwrap();
        let vendor_dependencies = vendor_dependency_paths(&manifest);
        assert!(
            vendor_dependencies.is_empty(),
            "ralphy-daemon must not link a vendor adapter crate: {vendor_dependencies:?}"
        );
    }

    #[test]
    fn vendor_dependency_scan_includes_target_specific_tables() {
        let manifest: toml::Value = toml::from_str(
            r#"
                [dependencies]
                serde = "1"

                [target.'cfg(windows)'.dependencies]
                ralphy-agent-trap = "1"
            "#,
        )
        .unwrap();

        assert_eq!(
            vendor_dependency_paths(&manifest),
            ["target.cfg(windows).dependencies.ralphy-agent-trap"]
        );
    }

    fn vendor_dependency_paths(manifest: &toml::Value) -> Vec<String> {
        fn visit(value: &toml::Value, path: &mut Vec<String>, found: &mut Vec<String>) {
            let Some(table) = value.as_table() else {
                return;
            };
            for (name, child) in table {
                path.push(name.clone());
                if name.ends_with("dependencies") {
                    if let Some(dependencies) = child.as_table() {
                        found.extend(
                            dependencies
                                .keys()
                                .filter(|dependency| dependency.starts_with("ralphy-agent-"))
                                .map(|dependency| {
                                    path.iter()
                                        .map(String::as_str)
                                        .chain(std::iter::once(dependency.as_str()))
                                        .collect::<Vec<_>>()
                                        .join(".")
                                }),
                        );
                    }
                }
                visit(child, path, found);
                path.pop();
            }
        }

        let mut found = Vec::new();
        visit(manifest, &mut Vec::new(), &mut found);
        found
    }
}
