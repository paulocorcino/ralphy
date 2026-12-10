#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ model\\ of\\ entries,\\ versions\\ and\\ limits'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v2-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/entries.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/tests/entries.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
]
GLOBS = []


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        for p in (sorted(TREE.glob(rel)) if any(c in rel for c in '*?[') else [TREE / rel]):
            for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
                if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                    hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_version_is_recorded_only_when_the_hash_changes', 'C1.2': 'ten_earlier_versions_are_kept_per_entry', 'C1.3': 'a_file_over_2_mb_is_refused', 'C1.4': 'an_entry_that_grows_over_2_mb_keeps_its_last_good_version', 'C1.5': 'a_vault_past_20_mb_drops_the_oldest_earlier_versions_first', 'C1.6': 'current_values_past_20_mb_refuse_the_capture_and_mark_the_entry', 'C1.7': 'a_missing_file_marks_its_entry_missing_on_disk', 'C1.8': 'remove_takes_the_entry_out_of_the_body'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
