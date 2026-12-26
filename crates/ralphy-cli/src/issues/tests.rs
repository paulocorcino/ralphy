use super::*;
use ralphy_core::{Issue, Usage, CONSOLIDATED_SPEC_MARKER, STOP_BEFORE_LABEL};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

mod board;

/// Serializes the tests that set the process-global `RALPHY_USAGE_DIR`.
static USAGE_LOCK: Mutex<()> = Mutex::new(());

/// A read-only tracker: read methods answer from scripted state; every
/// mutating method bumps `mutations` (asserted to stay `0` — criterion #6).
#[derive(Default)]
struct FakeTracker {
    open: HashSet<u64>,
    comments: HashMap<u64, Vec<String>>,
    mutations: RefCell<usize>,
}

impl IssueTracker for FakeTracker {
    fn close(&self, _n: u64, _c: &str) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn write_evidence(&self, _n: u64, _b: &str, _v: &[ralphy_core::Verdict]) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn comment(&self, _n: u64, _b: &str) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn add_label(&self, _n: u64, _l: &str) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn remove_label(&self, _n: u64, _l: &str) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn create_issue(&self, _t: &str, _b: &str, _l: &[String]) -> Result<u64> {
        *self.mutations.borrow_mut() += 1;
        Ok(0)
    }
    fn upsert_marked_comment(&self, _n: u64, _m: &str, _b: &str) -> Result<()> {
        *self.mutations.borrow_mut() += 1;
        Ok(())
    }
    fn is_closed(&self, number: u64) -> Result<bool> {
        Ok(!self.open.contains(&number))
    }
    fn issue_comments(&self, number: u64) -> Result<Vec<String>> {
        Ok(self.comments.get(&number).cloned().unwrap_or_default())
    }
}

fn issue(number: u64, labels: &[&str], body: &str) -> Issue {
    Issue {
        number,
        title: format!("issue {number}"),
        body: body.to_owned(),
        labels: labels.iter().map(ToString::to_string).collect(),
        comments: Vec::new(),
    }
}

/// No tracker of this file has a close comment, so the repo is never asked.
fn repo() -> GitRepo {
    GitRepo::new("unused")
}

fn human() -> Vec<String> {
    ["needs-info", "wontfix"]
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn spec(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(ToString::to_string).collect()
}

/// A structured comment for the `show_view` call sites.
fn comment(author: &str, at: &str, body: &str) -> github::IssueComment {
    github::IssueComment {
        author: author.to_owned(),
        created_at: at.to_owned(),
        body: body.to_owned(),
    }
}

#[test]
fn parse_show_spec_accepts_both_forms() {
    assert_eq!(parse_show_spec(&spec(&[])).unwrap(), None);
    assert_eq!(parse_show_spec(&spec(&["302"])).unwrap(), Some(302));
    assert_eq!(parse_show_spec(&spec(&["show", "302"])).unwrap(), Some(302));

    let bare = parse_show_spec(&spec(&["show"])).unwrap_err().to_string();
    assert!(
        bare.contains("needs an issue number"),
        "bare `show` must name the missing number: {bare}"
    );
    // ADR-0020's amendment makes the MESSAGE the contract (an explicit error, not
    // a clap usage error), and the wrong token is named for `["302","303"]`.
    for (bad, blamed) in [(vec!["abc"], "`abc`"), (vec!["302", "303"], "`303`")] {
        let err = parse_show_spec(&spec(&bad)).unwrap_err().to_string();
        assert!(
            err.contains("unrecognized issue selector") && err.contains(blamed),
            "must reject {bad:?} naming {blamed}, not silently list the queue: {err}"
        );
    }
}

#[test]
fn render_json_emits_full_key_set_and_fields_selects_subset() {
    let queue = vec![issue(7, &["queue"], "")];
    let tr = FakeTracker::default();
    let view = resolve_queue_view(&queue, &[], &human(), &tr, &repo()).unwrap();

    // Full JSON: every issue carries exactly the seven contract keys.
    let json = render_json(&view, None).unwrap();
    let val: Value = serde_json::from_str(&json).unwrap();
    let obj = val[0].as_object().unwrap();
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut expected = vec![
        "number",
        "title",
        "labels",
        "queue_status",
        "skip_reason",
        "blocked_by",
        "position",
    ];
    expected.sort_unstable();
    assert_eq!(keys, expected);
    assert_eq!(obj["queue_status"], "eligible");

    // `--fields number,queue_status` yields ONLY those two keys.
    let fields = vec!["number".to_owned(), "queue_status".to_owned()];
    let json = render_json(&view, Some(&fields)).unwrap();
    let val: Value = serde_json::from_str(&json).unwrap();
    let obj = val[0].as_object().unwrap();
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["number", "queue_status"]);
}

#[test]
fn render_text_shows_a_row_for_each_status() {
    let queue = vec![
        issue(1, &[STOP_BEFORE_LABEL], ""),
        issue(2, &["needs-info"], ""),
        issue(3, &[], "## Blocked by\n- #99\n"),
        issue(4, &[], ""),
    ];
    let mut tr = FakeTracker::default();
    tr.open.insert(99);
    let view = resolve_queue_view(&queue, &[], &human(), &tr, &repo()).unwrap();
    let text = render_text(&view, None);
    // One line per issue, each carrying its status word and reason cell.
    assert!(
        text.contains("#1") && text.contains("stop_before"),
        "{text}"
    );
    assert!(
        text.contains("#2") && text.contains("skipped") && text.contains("needs-info"),
        "{text}"
    );
    assert!(
        text.contains("#3") && text.contains("blocked") && text.contains("by #99"),
        "{text}"
    );
    assert!(
        text.contains("#4") && text.contains("eligible") && text.contains("pos 1"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 4, "one row per issue: {text}");
}

#[test]
fn render_text_empty_queue_names_active_filter() {
    let empty = QueueView {
        count: 0,
        order: vec![],
        stop_before: None,
        issues: vec![],
    };
    // Unfiltered: the plain notice.
    assert_eq!(render_text(&empty, None), "No open issues in the queue.");
    // Filtered: the notice names the assignee.
    let filtered = render_text(&empty, Some("@me"));
    assert!(filtered.contains("@me"), "got: {filtered}");
    assert!(filtered.contains("assigned to"), "got: {filtered}");
}

#[test]
fn show_view_json_carries_body_spec_labels_judgment_and_history() {
    let _g = USAGE_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("ralphy-issues-show-{}", std::process::id()));
    // the scratch directory may be gone
    match std::fs::remove_dir_all(&dir) {
        Ok(()) | Err(_) => {}
    }
    std::env::set_var("RALPHY_USAGE_DIR", &dir);

    // Seed the ledger: two rows for #7 (plan + execute) and an unrelated #8 row.
    let slug = "o/r";
    let rec = |issue: u64, phase: &str, out: u64| ralphy_core::ledger::LedgerRecord {
        project: slug.to_owned(),
        actor_email: "t@example.com".into(),
        actor_name: "T".into(),
        ralphy_version: "0.0.0".into(),
        issue,
        phase: phase.to_owned(),
        agent: "scripted".into(),
        model: "claude-opus-4".into(),
        session_id: None,
        run_id: None,
        outcome: "ok".into(),
        tokens: Usage {
            input: 100,
            output: out,
            cache_read: 0,
            cache_creation: 0,
            model: None,
        },
        ts: "2026-07-03T10:00:00Z".into(),
    };
    ralphy_core::ledger::append(&rec(7, "plan", 10)).unwrap();
    ralphy_core::ledger::append(&rec(7, "execute", 20)).unwrap();
    ralphy_core::ledger::append(&rec(8, "plan", 5)).unwrap();

    let history = issue_history(slug, 7);
    assert_eq!(history.len(), 2, "only #7's two rows");

    let issue = issue(7, &["queue"], "the issue body");
    let comments = vec![comment(
        "octocat",
        "2026-07-23T17:21:43Z",
        &format!("{CONSOLIDATED_SPEC_MARKER}\n## Consolidated spec\nthe real spec\n"),
    )];
    let tr = FakeTracker::default();
    let view = show_view(&issue, &comments, &history, &human(), (&tr, &repo())).unwrap();
    let json = render_show_json(&view, None).unwrap();
    let val: Value = serde_json::from_str(&json).unwrap();

    assert_eq!(val["number"], 7);
    assert_eq!(val["body"], "the issue body");
    assert_eq!(val["labels"], serde_json::json!(["queue"]));
    assert_eq!(val["queue_status"], "eligible");
    // The detail view carries no list-relative `position`.
    assert!(
        val.get("position").is_none(),
        "show detail must not carry a position: {val}"
    );
    assert!(
        val["consolidated_spec"]
            .as_str()
            .unwrap()
            .contains("the real spec"),
        "consolidated_spec surfaced: {val}"
    );
    let hist = val["history"].as_array().unwrap();
    assert_eq!(hist.len(), 2);
    assert_eq!(hist[0]["phase"], "plan");
    assert_eq!(hist[0]["tokens"], 110); // 100 input + 10 output
    assert_eq!(hist[1]["phase"], "execute");
    assert_eq!(hist[1]["tokens"], 120);
    crate::golden::check(
        "issue.show",
        serde_json::json!({ "status": "ok", "issue": val }),
        &[],
    );

    std::env::remove_var("RALPHY_USAGE_DIR");
    // the scratch directory may be gone
    match std::fs::remove_dir_all(&dir) {
        Ok(()) | Err(_) => {}
    }
}

/// ADR-0020's amendment (#302) pins this name: `comments[]` carries the
/// structured record the drawer renders, not a bare string.
#[test]
fn show_view_json_includes_comments() {
    let issue = issue(7, &["queue"], "the issue body");
    let comments = vec![comment("octocat", "2026-07-23T17:21:43Z", "a comment")];
    let tr = FakeTracker::default();
    let view = show_view(&issue, &comments, &[], &human(), (&tr, &repo())).unwrap();
    let json = render_show_json(&view, None).unwrap();
    let val: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(val["body"], "the issue body");
    assert_eq!(
        val["comments"][0],
        serde_json::json!({
            "author": "octocat",
            "at": "2026-07-23T17:21:43Z",
            "body": "a comment",
        })
    );
}

#[test]
fn show_text_renders_comment_author_and_date() {
    let issue = issue(7, &["queue"], "the issue body");
    let comments = vec![comment("octocat", "2026-07-23T17:21:43Z", "a comment")];
    let tr = FakeTracker::default();
    let view = show_view(&issue, &comments, &[], &human(), (&tr, &repo())).unwrap();
    let text = render_show_text(&view);
    assert!(
        text.contains("octocat  2026-07-23T17:21:43Z"),
        "the comment must name its author and date: {text}"
    );
    assert!(text.contains("a comment"), "got: {text}");
}

#[test]
fn push_without_events_url_errors_naming_events_url() {
    // Criterion: `--push` with no `events.url` configured fails with a clear
    // message naming `events.url`. Point the events store at an empty temp dir
    // and drive `push_snapshot` directly (no `gh` needed).
    let _g = crate::events::config::ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("ralphy-issues-push-{}", std::process::id()));
    // the scratch directory may be gone
    match std::fs::remove_dir_all(&dir) {
        Ok(()) | Err(_) => {}
    }
    std::env::set_var("RALPHY_EVENTS_DIR", &dir);

    let queue = vec![issue(7, &["queue"], "")];
    let tr = FakeTracker::default();
    let view = resolve_queue_view(&queue, &[], &human(), &tr, &repo()).unwrap();

    let err = push_snapshot(std::path::Path::new("."), &view, None).unwrap_err();
    assert!(
        err.to_string().contains("events.url"),
        "error must name events.url: {err}"
    );

    std::env::remove_var("RALPHY_EVENTS_DIR");
    // the scratch directory may be gone
    match std::fs::remove_dir_all(&dir) {
        Ok(()) | Err(_) => {}
    }
}

#[test]
fn list_and_show_never_mutate_the_tracker() {
    // Criterion #6: the surface is read-only. Drive both the list resolution
    // (over a blocked issue, exercising is_closed/open_children/issue_labels)
    // and the show view, then assert zero mutations. Since #302 the detail
    // thread is fetched by the free `github::issue_comments_detailed` rather
    // than through the port, so this covers the tracker calls only.
    let mut tr = FakeTracker::default();
    tr.open.insert(99);
    tr.comments.insert(7, vec!["a comment".into()]);

    let queue = vec![
        issue(3, &[], "## Blocked by\n- #99\n"),
        issue(7, &["queue"], ""),
    ];
    drop(resolve_queue_view(&queue, &[], &human(), &tr, &repo()).unwrap());

    let issue = issue(7, &["queue"], "body");
    let comments: Vec<_> = tr
        .issue_comments(7)
        .unwrap()
        .iter()
        .map(|b| comment("octocat", "2026-07-23T17:21:43Z", b))
        .collect();
    drop(show_view(&issue, &comments, &[], &human(), (&tr, &repo())).unwrap());

    assert_eq!(
        *tr.mutations.borrow(),
        0,
        "the query surface must never mutate the tracker"
    );
}

fn refusal(board: bool, push: bool, show: Option<u64>, format: Format) -> String {
    refuse_queue_mode(board, push, show, format)
        .unwrap_err()
        .to_string()
}

#[test]
fn board_with_show_is_refused_before_the_format_is_checked() {
    let why = refusal(true, false, Some(7), Format::Text);
    assert_eq!(
        why,
        "`--board` emits the whole board fold and cannot be combined with `show <n>`"
    );
}

#[test]
fn board_needs_json() {
    assert_eq!(
        refusal(true, false, None, Format::Text),
        "`--board` requires `--format json`"
    );
}

#[test]
fn push_with_show_is_refused() {
    assert_eq!(
        refusal(false, true, Some(7), Format::Json),
        "`--push` emits the whole queue snapshot and cannot be combined with `show <n>`"
    );
}

#[test]
fn a_queue_mode_that_fits_its_arguments_is_not_refused() {
    refuse_queue_mode(true, false, None, Format::Json).unwrap();
    refuse_queue_mode(false, true, None, Format::Text).unwrap();
    refuse_queue_mode(false, false, Some(7), Format::Text).unwrap();
    refuse_queue_mode(false, false, None, Format::Json).unwrap();
}

/// A repo where every branch has work that HEAD lacks.
struct OffHead;

impl Repo for OffHead {
    fn current_branch(&self) -> Result<String> {
        Ok("afk/run-b".to_owned())
    }
    fn head_sha(&self) -> Result<String> {
        Ok("abc".to_owned())
    }
    fn project_slug(&self) -> String {
        "owner/repo".to_owned()
    }
    fn branch_is_off_head(&self, _branch: &str) -> Result<bool> {
        Ok(true)
    }
}

#[test]
fn a_blocker_closed_on_another_branch_shows_the_branch_in_the_list_and_the_detail() {
    let blocked = issue(5, &["queue"], "## Blocked by\n- #2\n");
    let close = "Closed by Ralphy run s (green on branch 'afk/run-a'; merge by hand).";
    let tr = FakeTracker {
        comments: HashMap::from([(2, vec![close.to_owned()])]),
        ..Default::default()
    };
    let reason = "#2 is closed on branch 'afk/run-a', which is not merged into this branch";

    let queue = vec![blocked.clone()];
    let view = resolve_queue_view(&queue, &[], &human(), &tr, &OffHead).unwrap();
    let list = render_text(&view, None);
    assert!(list.contains("blocked") && list.contains(reason), "{list}");

    let detail = show_view(&blocked, &[], &[], &human(), (&tr, &OffHead)).unwrap();
    let text = render_show_text(&detail);
    assert!(text.contains(&format!("blocked: {reason}")), "{text}");
}
