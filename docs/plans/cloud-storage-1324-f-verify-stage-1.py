#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ open\\ a\\ cloud\\ copy\\ without\\ installing\\ it,\\ and\\ delete\\ a\\ cloud\\ copy'
REPORT = 'docs/plans/cloud-storage-1324-f-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud/opened.rs',
    'crates/ralphy-daemon/src/vault/cloud/opened/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/restore.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(an_opened_copy_writes_nothing)|test(a_wrong_password_opens_no_copy)|test(an_entry_of_an_opened_copy_lands_in_the_chosen_checkout)|test(an_opened_copy_is_forgotten_after_15_minutes)|test(delete_removes_only_that_cloud_copy)|test(a_deleted_copy_is_not_found)|test(a_bearer_cannot_open_or_delete_a_cloud_copy)'", expect={'C1.1': 'an_opened_copy_writes_nothing', 'C1.2': 'a_wrong_password_opens_no_copy', 'C1.3': 'an_entry_of_an_opened_copy_lands_in_the_chosen_checkout', 'C1.4': 'an_opened_copy_is_forgotten_after_15_minutes', 'C1.5': 'delete_removes_only_that_cloud_copy', 'C1.6': 'a_deleted_copy_is_not_found', 'C1.7': 'a_bearer_cannot_open_or_delete_a_cloud_copy'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
