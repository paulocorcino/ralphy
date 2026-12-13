#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-d: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ keep\\ 5\\ versions\\ per\\ cloud\\ copy\\ and\\ report\\ conflicts'
REPORT = 'docs/plans/cloud-storage-1324-d-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud/history.rs',
    'crates/ralphy-daemon/src/vault/cloud/history/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/cloud.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/verb/class.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/access.rs',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(seven_sends_keep_the_five_newest_versions)|test(two_daemons_from_one_parent_make_a_conflict)|test(picking_a_version_deletes_only_the_losing_head)|test(ralphy_deletes_nothing_else_in_the_provider)|test(a_pick_of_a_non_head_is_refused)|test(a_failed_rotation_is_tried_again)|test(a_bearer_cannot_pick_a_version)'", expect={'C1.1': 'seven_sends_keep_the_five_newest_versions', 'C1.2': 'two_daemons_from_one_parent_make_a_conflict', 'C1.3': 'picking_a_version_deletes_only_the_losing_head', 'C1.4': 'ralphy_deletes_nothing_else_in_the_provider', 'C1.5': 'a_pick_of_a_non_head_is_refused', 'C1.6': 'a_failed_rotation_is_tried_again', 'C1.7': 'a_bearer_cannot_pick_a_version'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
