#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-w1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(core\\):\\ an\\ inventory\\ of\\ working\\ trees\\ and\\ the\\ record\\ of\\ their\\ origin'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w1-stage-2-report.md'
FILES = [
    'crates/ralphy-core/src/lib.rs',
    'crates/ralphy-core/src/agent_worktrees.rs',
    'crates/ralphy-core/src/agent_worktrees/record.rs',
    'crates/ralphy-core/src/agent_worktrees/state.rs',
    'crates/ralphy-core/src/agent_worktrees/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-core --locked', expect={'C2.1': 'inventory_sorts_checkout_agent_and_operator_trees', 'C2.2': 'a_closed_origin_records_only_new_trees_that_are_not_checkouts', 'C2.3': 'a_tree_made_by_hand_has_no_origin', 'C2.4': 'states_name_changes_commits_live_locks_and_finished_trees', 'C2.5': 'an_unreadable_lock_reason_counts_as_alive', 'C2.6': 'a_record_entry_whose_tree_git_no_longer_lists_is_dropped', 'C2.7': 'two_overlapping_origins_both_record_the_tree', 'C2.8': 'a_tree_outside_the_primary_root_is_marked_outside'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
