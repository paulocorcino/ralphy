use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::scan_grok;
use crate::{GrokScan, InteractiveRecord, RegisteredRepo, Tokens};

/// The `usage.json` of a real session with one subagent: 4 calls, 1 of them
/// made by the subagent.
const WITH_SUBAGENT: &str = include_str!("fixtures/usage.json");
const ID: &str = "cf391443";

/// Write one session of the store under `home`.
pub(crate) fn seed(home: &Path, id: &str, usage: Option<&str>) {
    let dir = home.join("agent-host").join("sessions").join(id);
    fs::create_dir_all(&dir).expect("the session folder");
    let meta = r#"{"createdAtMs":1798827130136,"workspacePaths":["C:\\other","C:\\repo"]}"#;
    fs::write(dir.join("meta.json"), meta).expect("meta.json");
    if let Some(usage) = usage {
        fs::write(dir.join("usage.json"), usage).expect("usage.json");
    }
}

fn scan(home: &Path, runs: &[&str], since: Option<&str>) -> Vec<InteractiveRecord> {
    scan_grok(&GrokScan {
        home,
        run_session_ids: &runs
            .iter()
            .map(|id| (*id).to_owned())
            .collect::<HashSet<_>>(),
        repos: &[RegisteredRepo {
            slug: "owner/repo".to_owned(),
            path: "c:/repo".to_owned(),
        }],
        since,
    })
}

#[test]
fn a_session_has_the_sum_of_its_turns_without_the_cached_tokens_in_the_input() {
    let home = tempfile::tempdir().expect("a temp dir");
    seed(home.path(), ID, Some(WITH_SUBAGENT));

    let expected = InteractiveRecord {
        agent: "grok".to_owned(),
        model: "grok-4.7".to_owned(),
        session_id: ID.to_owned(),
        project: Some("owner/repo".to_owned()),
        actor_email: None,
        tokens: Some(Tokens {
            input: 33_005,
            output: 333,
            cache_read: 68_480,
            cache_creation: 0,
        }),
        first_ts: "2027-01-01T18:12:10.136+00:00".to_owned(),
        last_ts: "2027-01-01T18:12:17.696024+00:00".to_owned(),
        lower_bound: false,
    };
    assert_eq!(scan(home.path(), &[], None), [expected]);
}

#[test]
fn a_session_of_a_run_is_not_an_interactive_one() {
    let home = tempfile::tempdir().expect("a temp dir");
    seed(home.path(), ID, Some(WITH_SUBAGENT));
    assert_eq!(scan(home.path(), &[ID], None), []);
}

#[test]
fn since_leaves_out_an_older_session() {
    let home = tempfile::tempdir().expect("a temp dir");
    seed(home.path(), ID, Some(WITH_SUBAGENT));
    assert_eq!(scan(home.path(), &[], Some("2027-01-02T00:00:00Z")), []);
}

#[test]
fn a_session_with_no_count_or_a_broken_one_does_not_hide_the_others() {
    let home = tempfile::tempdir().expect("a temp dir");
    seed(home.path(), "subagent", None);
    seed(home.path(), "broken", Some("{\"session\":"));
    let no_call = r#"{"updatedAt":"2027-01-01T20:47:56Z","session":{"inputTokens":0}}"#;
    seed(home.path(), "no-call", Some(no_call));
    seed(home.path(), ID, Some(WITH_SUBAGENT));

    let ids: Vec<_> = scan(home.path(), &[], None)
        .into_iter()
        .map(|record| record.session_id)
        .collect();
    assert_eq!(ids, [ID]);
}

#[test]
fn a_missing_store_has_no_records() {
    let home = tempfile::tempdir().expect("a temp dir");
    assert_eq!(scan(&home.path().join("absent"), &[], None), []);
}
