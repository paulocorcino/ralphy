#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-w2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(core\\):\\ a\\ queue\\ item\\ fails\\ when\\ its\\ agent\\ leaves\\ a\\ working\\ tree\\ outside\\ the\\ project'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w2-stage-1-report.md'
FILES = [
    'crates/ralphy-core/src/runner/queue_run.rs',
    'crates/ralphy-core/src/runner/queue_run/worktree_check.rs',
    'crates/ralphy-core/src/runner/types.rs',
    'crates/ralphy-core/src/repo.rs',
    'crates/ralphy-core/src/emit.rs',
    'crates/ralphy-cli/src/runstate/event.rs',
    'crates/ralphy-cli/src/runstate/event/worktree.rs',
    'crates/ralphy-cli/src/runstate/roundtrip/issue.rs',
    'crates/ralphy-core/tests/queue/agent_worktree.rs',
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
V.run_proofs('cargo nextest run -p ralphy-core --locked', expect={'C1.1': 'an_item_that_left_a_tree_outside_ends_non_green_with_its_path', 'C1.2': 'the_tree_left_outside_is_still_there_after_the_item', 'C1.3': 'with_allow_outside_on_the_same_item_ends_green_and_is_recorded', 'C1.4': 'a_tree_left_by_an_earlier_item_does_not_fail_the_next'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.5': 'every_decoder_arm_has_a_pin'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
