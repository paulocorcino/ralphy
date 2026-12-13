#!/usr/bin/env python3
"""Stage 2 of cloud-storage-1324-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(storage\\-gdrive\\):\\ the\\ file\\ verbs\\ on\\ Drive\\ API\\ v3'
REPORT = 'docs/plans/cloud-storage-1324-b-stage-2-report.md'
FILES = [
    'crates/ralphy-storage-gdrive/src/lib.rs',
    'crates/ralphy-storage-gdrive/src/drive.rs',
    'crates/ralphy-storage-gdrive/src/drive/query.rs',
    'crates/ralphy-storage-gdrive/src/tests.rs',
    'crates/ralphy-storage-gdrive/src/tests/fake.rs',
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
V.run_proofs("cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(the_contract_holds_for_google_drive)|test(a_large_file_uses_the_resumable_upload)|test(a_full_drive_is_quota_full)|test(folders_are_made_once)|test(a_silent_server_is_unreachable)|test(an_answer_of_the_wrong_shape_is_refused)|test(a_body_over_the_cap_is_refused)'", expect={'C2.1': 'the_contract_holds_for_google_drive', 'C2.2': 'a_large_file_uses_the_resumable_upload', 'C2.3': 'a_full_drive_is_quota_full', 'C2.4': 'folders_are_made_once', 'C2.5': 'a_silent_server_is_unreachable', 'C2.6': 'an_answer_of_the_wrong_shape_is_refused', 'C2.7': 'a_body_over_the_cap_is_refused'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
