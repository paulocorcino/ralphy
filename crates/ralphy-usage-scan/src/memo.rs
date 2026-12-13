//! The per-file memo of the Claude and Codex scans: a transcript file whose size
//! and modified time match its last parse is not parsed again. The memo lives in
//! memory only, so the scan still writes nothing (ADR-0033 §2, amended by #1270).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::walk::FileStamp;
use crate::InteractiveRecord;

/// What one transcript file gave at its last parse. The records carry no
/// project or actor: attribution reads the repo registry, which changes
/// without the file changing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Parsed {
    pub(crate) records: Vec<InteractiveRecord>,
    /// The Codex `session_meta.id`; `None` for Claude.
    pub(crate) meta_id: Option<String>,
    /// The Codex `session_meta.cwd`; `None` for Claude.
    pub(crate) cwd: Option<String>,
}

#[derive(Debug)]
struct Entry {
    stamp: FileStamp,
    parsed: Parsed,
}

/// The parse of each transcript file, keyed by its path, kept between scans.
/// Create one with `FileMemo::default()` and pass it to every scan.
#[derive(Debug, Default)]
pub struct FileMemo {
    entries: HashMap<PathBuf, Entry>,
    parses: u64,
}

impl FileMemo {
    /// How many files the scans have parsed through this memo.
    pub fn files_parsed(&self) -> u64 {
        self.parses
    }

    /// `true` when the memo holds the parse of the file at `path`.
    pub fn holds(&self, path: &Path) -> bool {
        self.entries.contains_key(path)
    }

    /// The parse of `path`: the memo's when `stamp` matches it, else a new one.
    /// `None` when the file cannot be read.
    fn read(
        &mut self,
        path: &Path,
        stamp: FileStamp,
        parse: impl FnOnce(&Path) -> Option<Parsed>,
    ) -> Option<Parsed> {
        if let Some(entry) = self.entries.get(path) {
            if entry.stamp == stamp && stamp.modified.is_some() {
                return Some(entry.parsed.clone());
            }
        }
        self.parses += 1;
        let Some(parsed) = parse(path) else {
            self.entries.remove(path);
            return None;
        };
        let entry = Entry {
            stamp,
            parsed: parsed.clone(),
        };
        self.entries.insert(path.to_path_buf(), entry);
        Some(parsed)
    }
}

/// One scan of one store through a memo: it notes each file it meets, and at
/// the end drops the memo's files under the store that it did not meet.
pub(crate) struct Pass<'m> {
    memo: &'m mut FileMemo,
    seen: HashSet<PathBuf>,
    since: Option<SystemTime>,
}

impl<'m> Pass<'m> {
    /// A pass that does not parse a file last written before `since`.
    pub(crate) fn new(memo: &'m mut FileMemo, since: Option<&str>) -> Self {
        let since = since
            .and_then(|s| ralphy_time::parse_rfc3339(s).ok())
            .map(|(ts, _)| {
                let millis = u64::try_from(ts.as_millisecond()).unwrap_or(0);
                SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
            });
        Self {
            memo,
            seen: HashSet::new(),
            since,
        }
    }

    /// The parse of `path`; `None` for a file older than `since` or unreadable.
    pub(crate) fn read(
        &mut self,
        path: &Path,
        stamp: FileStamp,
        parse: impl FnOnce(&Path) -> Option<Parsed>,
    ) -> Option<Parsed> {
        self.seen.insert(path.to_path_buf());
        if stamp.is_before(self.since) {
            return None;
        }
        self.memo.read(path, stamp, parse)
    }

    /// Drop the memo's files under `root` that this pass did not meet.
    pub(crate) fn finish(self, root: &Path) {
        let seen = self.seen;
        self.memo
            .entries
            .retain(|path, _| !path.starts_with(root) || seen.contains(path));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use super::FileMemo;
    use crate::{scan_claude, scan_codex, ClaudeScan, CodexScan, InteractiveRecord};

    fn claude_line(id: &str, input: u64) -> String {
        format!(
            "{{\"requestId\":\"r-{id}\",\"timestamp\":\"2099-07-10T10:00:00Z\",\
             \"message\":{{\"id\":\"{id}\",\"model\":\"claude-opus-4-8\",\
             \"usage\":{{\"input_tokens\":{input},\"output_tokens\":5,\
             \"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":0}}}}}}\n"
        )
    }

    fn rollout(id: &str) -> String {
        [
            format!(
                "{{\"timestamp\":\"2099-07-10T10:00:00Z\",\"type\":\"session_meta\",\
                 \"payload\":{{\"id\":\"{id}\",\"cwd\":\"/nowhere\"}}}}"
            ),
            "{\"timestamp\":\"2099-07-10T10:00:00Z\",\"type\":\"turn_context\",\
             \"payload\":{\"model\":\"gpt-5.3-codex\"}}"
                .to_owned(),
            "{\"timestamp\":\"2099-07-10T10:00:01Z\",\"type\":\"event_msg\",\
             \"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":\
             {\"input_tokens\":1000,\"cached_input_tokens\":800,\"output_tokens\":200}}}}"
                .to_owned(),
        ]
        .join("\n")
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().expect("a fixture has a folder")).expect("folder");
        fs::write(path, content).expect("the fixture is written");
    }

    /// Two Claude transcripts and two Codex rollouts, one of them archived.
    fn fixtures(root: &Path) {
        write(&root.join("claude/ws-a/s1.jsonl"), &claude_line("m1", 100));
        write(&root.join("claude/ws-b/s2.jsonl"), &claude_line("m9", 40));
        write(
            &root.join("codex/sessions/2099/rollout-a.jsonl"),
            &rollout("sess-a"),
        );
        write(
            &root.join("codex/archived_sessions/rollout-b.jsonl"),
            &rollout("sess-b"),
        );
    }

    fn scan_all(
        root: &Path,
        mut memo: Option<&mut FileMemo>,
        since: Option<&str>,
    ) -> Vec<InteractiveRecord> {
        let runs = HashSet::new();
        let mut out = scan_claude(&mut ClaudeScan {
            projects_dir: &root.join("claude"),
            run_session_ids: &runs,
            repos: &[],
            since,
            memo: memo.as_deref_mut(),
        });
        out.extend(scan_codex(&mut CodexScan {
            codex_dir: &root.join("codex"),
            run_session_ids: &runs,
            repos: &[],
            since,
            memo,
        }));
        out.sort_by(|a, b| (&a.agent, &a.session_id).cmp(&(&b.agent, &b.session_id)));
        out
    }

    #[test]
    fn an_unchanged_file_is_not_parsed_again() {
        let tmp = tempfile::tempdir().expect("temp dir");
        fixtures(tmp.path());
        let mut memo = FileMemo::default();
        let first = scan_all(tmp.path(), Some(&mut memo), None);
        assert_eq!(memo.files_parsed(), 4);
        let second = scan_all(tmp.path(), Some(&mut memo), None);
        assert_eq!(memo.files_parsed(), 4, "the second scan parsed a file");
        assert_eq!(second, first);
        assert_eq!(second.len(), 4);
    }

    #[test]
    fn a_changed_file_is_parsed_again() {
        let tmp = tempfile::tempdir().expect("temp dir");
        fixtures(tmp.path());
        let mut memo = FileMemo::default();
        scan_all(tmp.path(), Some(&mut memo), None);
        let changed = tmp.path().join("claude/ws-a/s1.jsonl");
        let mut text = fs::read_to_string(&changed).expect("read");
        text.push_str(&claude_line("m2", 7));
        fs::write(&changed, text).expect("appended");

        let records = scan_all(tmp.path(), Some(&mut memo), None);
        assert_eq!(memo.files_parsed(), 5, "exactly the changed file is parsed");
        let s1 = records.iter().find(|r| r.session_id == "s1").expect("s1");
        assert_eq!(s1.tokens.as_ref().map(|t| t.input), Some(107));
    }

    #[test]
    fn a_file_older_than_since_is_not_parsed() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let old = tmp.path().join("claude/ws-a/old.jsonl");
        write(&old, &claude_line("m1", 100));
        let now = SystemTime::now();
        let day = Duration::from_hours(24);
        fs::File::options()
            .write(true)
            .open(&old)
            .expect("open")
            .set_modified(now - day)
            .expect("the modified time is set");
        let since = ralphy_time::secs_z(jiff::Timestamp::now());

        let mut memo = FileMemo::default();
        let records = scan_all(tmp.path(), Some(&mut memo), Some(&since));
        assert_eq!(memo.files_parsed(), 0);
        assert_eq!(records, Vec::new());
    }

    #[test]
    fn a_memo_scan_returns_the_records_of_a_full_scan() {
        let tmp = tempfile::tempdir().expect("temp dir");
        fixtures(tmp.path());
        let mut memo = FileMemo::default();
        let cold = scan_all(tmp.path(), Some(&mut memo), None);
        let warm = scan_all(tmp.path(), Some(&mut memo), None);
        let full = scan_all(tmp.path(), None, None);
        assert_eq!(cold, full);
        assert_eq!(warm, full);
    }

    #[test]
    fn a_removed_file_leaves_the_memo() {
        let tmp = tempfile::tempdir().expect("temp dir");
        fixtures(tmp.path());
        let mut memo = FileMemo::default();
        scan_all(tmp.path(), Some(&mut memo), None);
        let gone = tmp.path().join("codex/archived_sessions/rollout-b.jsonl");
        assert!(memo.holds(&gone));
        fs::remove_file(&gone).expect("removed");

        let records = scan_all(tmp.path(), Some(&mut memo), None);
        assert!(!records.iter().any(|r| r.session_id == "sess-b"));
        assert!(!memo.holds(&gone), "the memo still holds a removed file");
        assert!(memo.holds(&tmp.path().join("claude/ws-a/s1.jsonl")));
    }

    #[test]
    fn a_shrunk_file_gives_the_smaller_sum() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let path = tmp.path().join("claude/ws-a/s1.jsonl");
        write(&path, &(claude_line("m1", 100) + &claude_line("m2", 7)));
        let mut memo = FileMemo::default();
        let first = scan_all(tmp.path(), Some(&mut memo), None);
        assert_eq!(first[0].tokens.as_ref().map(|t| t.input), Some(107));

        write(&path, &claude_line("m1", 100));
        let second = scan_all(tmp.path(), Some(&mut memo), None);
        assert_eq!(second[0].tokens.as_ref().map(|t| t.input), Some(100));
    }
}
