#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-w3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ worktree\\ origin\\ start\\ and\\ end,\\ and\\ gc\\ of\\ one\\ tree\\ on\\ request'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w3-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/mutate.rs',
    'crates/ralphy-cli/src/mutate/worktree_origin.rs',
    'crates/ralphy-cli/src/mutate/worktree_gc.rs',
    'crates/ralphy-core/src/agent_worktrees.rs',
    'crates/ralphy-core/src/agent_worktrees/remove_one.rs',
    'crates/ralphy-cli/tests/verbs/worktree_origin.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.1': 'origin_end_lists_a_tree_made_since_origin_start', 'C1.2': 'origin_end_marks_a_tree_outside_the_primary', 'C1.3': 'gc_path_refuses_a_tree_of_the_operator', 'C1.4': 'gc_path_refuses_a_checkout', 'C1.5': 'gc_path_without_discard_keeps_a_tree_with_changes', 'C1.6': 'gc_path_with_discard_removes_it_and_keeps_an_unmerged_branch', 'C1.7': 'gc_path_refuses_a_tree_whose_origin_is_live'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
