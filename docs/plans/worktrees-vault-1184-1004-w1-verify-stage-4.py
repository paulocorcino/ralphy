#!/usr/bin/env python3
"""Stage 4 of worktrees-vault-1184-1004-w1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ worktree\\ gc,\\ every\\ tree\\ in\\ worktree\\ list,\\ and\\ the\\ allow_outside\\ setting'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w1-stage-4-report.md'
FILES = [
    'crates/ralphy-cli/src/mutate.rs',
    'crates/ralphy-cli/src/mutate/worktree_gc.rs',
    'crates/ralphy-core/src/settings.rs',
    'crates/ralphy-cli/src/config.rs',
    'crates/ralphy-cli/src/config/write.rs',
    'crates/ralphy-cli/src/config/view.rs',
    'crates/ralphy-cli/tests/verbs/worktree_gc.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'changelog.d/1185.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C4.1': 'worktree_gc_removes_a_finished_agent_worktree', 'C4.2': 'worktree_gc_dry_run_removes_nothing', 'C4.3': 'worktree_list_json_gives_kind_origin_and_state_for_every_tree', 'C4.4': 'worktree_list_prints_json_and_a_starred_primary', 'C4.5': 'allow_outside_round_trips_through_config_set_and_view'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-core --locked', expect={'C4.6': 'allow_outside_defaults_to_off'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C4.7', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
