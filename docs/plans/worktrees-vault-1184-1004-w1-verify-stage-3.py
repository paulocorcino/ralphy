#!/usr/bin/env python3
"""Stage 3 of worktrees-vault-1184-1004-w1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(core\\):\\ the\\ collector\\ of\\ finished\\ agent\\ worktrees\\ runs\\ when\\ a\\ queue\\ run\\ ends'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w1-stage-3-report.md'
FILES = [
    'crates/ralphy-core/src/agent_worktrees/collect.rs',
    'crates/ralphy-core/src/agent_worktrees.rs',
    'crates/ralphy-core/src/agent_worktrees/tests/collect.rs',
    'crates/ralphy-core/src/agent_worktrees/tests.rs',
    'crates/ralphy-core/src/repo.rs',
    'crates/ralphy-core/src/runner.rs',
    'crates/ralphy-core/tests/queue/agent_worktree.rs',
    'crates/ralphy-core/tests/queue/main.rs',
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
V.run_proofs('cargo nextest run -p ralphy-core --locked', expect={'C3.1': 'collect_removes_a_finished_tree_and_its_merged_branch', 'C3.2': 'collect_keeps_each_unfinished_tree_with_its_reason', 'C3.3': 'collect_unlocks_and_removes_a_tree_locked_by_a_dead_process', 'C3.4': 'collect_prunes_a_tree_whose_folder_is_gone', 'C3.5': 'a_dry_run_removes_nothing_and_lists_what_it_would_remove', 'C3.7': 'a_queue_run_records_the_tree_its_agent_made_with_the_run_as_origin', 'C3.8': 'a_queue_run_collects_a_finished_tree_when_it_ends'}, timeout=5400)
grep('C3.6', '"--force"|"-D"', ['crates/ralphy-core/src/agent_worktrees/'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
