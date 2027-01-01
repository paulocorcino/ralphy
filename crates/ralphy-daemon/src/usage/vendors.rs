//! The vendor fan-out of the usage scan: one scan per vendor store, joined into
//! the interactive records of this daemon (ADR-0033 §2/§6, ADR-0040 Tier 4).

use std::collections::HashSet;

use ralphy_usage_scan::{
    scan_antigravity, scan_claude, scan_codex, scan_copilot, scan_cursor, scan_grok, scan_kimi,
    scan_opencode, AntigravityScan, ClaudeScan, CodexScan, CopilotScan, CursorScan, FileMemo,
    GrokScan, KimiScan, OpenCodeScan, RegisteredRepo,
};

use crate::registry::RegistryStore;
use crate::StorePaths;

/// Scan every vendor store for interactive usage records, minus the sessions the
/// ledger owns (`session_id` in `run_records`), each as JSON (ADR-0033 §2/§6).
/// `registry.repos` gives the project/actor. Read-only: the Copilot scan reads a
/// private copy. Cursor `tokens` is always `null` (ADR-0042 D11). A record has
/// `lower_bound` when the Antigravity scan could not decode a row (ADR-0086).
pub fn interactive_records(
    stores: &StorePaths,
    registry: &RegistryStore,
    run_records: &[serde_json::Value],
    since: Option<&str>,
) -> Vec<serde_json::Value> {
    interactive_records_through(
        &mut FileMemo::default(),
        stores,
        registry,
        run_records,
        since,
    )
}

/// [`interactive_records`], with the Claude and Codex scans reading through
/// `memo`, so a transcript unchanged since an earlier scan is not parsed again.
pub(crate) fn interactive_records_through(
    memo: &mut FileMemo,
    stores: &StorePaths,
    registry: &RegistryStore,
    run_records: &[serde_json::Value],
    since: Option<&str>,
) -> Vec<serde_json::Value> {
    let run_session_ids: HashSet<String> = run_records
        .iter()
        .filter_map(|r| r.get("session_id").and_then(|v| v.as_str()))
        .map(str::to_owned)
        .collect();
    let repos: Vec<RegisteredRepo> = registry
        .repos
        .iter()
        .map(|(key, entry)| RegisteredRepo {
            slug: entry.project_identity(key).to_owned(),
            path: entry.path.clone(),
        })
        .collect();
    let claude = scan_claude(&mut ClaudeScan {
        projects_dir: &stores.claude_projects_dir,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
        memo: Some(&mut *memo),
    });
    let codex = scan_codex(&mut CodexScan {
        codex_dir: &stores.codex_dir,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
        memo: Some(memo),
    });
    let opencode = scan_opencode(&OpenCodeScan {
        db_path: &stores.opencode_db,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    let kimi = scan_kimi(&KimiScan {
        kimi_dir: &stores.kimi_dir,
        kimi_code_dir: &stores.kimi_code_dir,
        kimi_owned_home: &stores.kimi_owned_home,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    let copilot = scan_copilot(&CopilotScan {
        db_path: &stores.copilot_db,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    let cursor = scan_cursor(&CursorScan {
        cursor_dir: &stores.cursor_dir,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    let grok = scan_grok(&GrokScan {
        home: &stores.grok_home,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    let antigravity = scan_antigravity(&AntigravityScan {
        root: &stores.antigravity_root,
        run_session_ids: &run_session_ids,
        repos: &repos,
        since,
    });
    claude
        .iter()
        .chain(codex.iter())
        .chain(opencode.iter())
        .chain(kimi.iter())
        .chain(copilot.iter())
        .chain(cursor.iter())
        .chain(grok.iter())
        .chain(antigravity.iter())
        .filter_map(|r| serde_json::to_value(r).ok())
        .collect()
}
