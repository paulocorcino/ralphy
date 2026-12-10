#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-w3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ consoles\\ record\\ their\\ agent\\ worktrees\\ and\\ the\\ collector\\ runs\\ at\\ console\\ end'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w3-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/argv.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/session/manager.rs',
    'crates/ralphy-daemon/src/session/manager/worktree_origin.rs',
    'crates/ralphy-daemon/src/session/manager/pump.rs',
    'crates/ralphy-daemon/src/worktree_notices.rs',
    'crates/ralphy-daemon/src/worktree_gc.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/ui-tests/wb-attention.test.mjs',
    'crates/ralphy-daemon/tests/worktree_console_origin.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'the_worktree_gc_verb_spawns_gc_with_closed_params', 'C2.2': 'a_console_records_its_origin_at_start_and_end', 'C2.3': 'a_console_in_the_home_folder_records_nothing', 'C2.4': 'daemon_start_collects_each_reachable_registered_repo', 'C2.5': 'a_tree_left_outside_by_a_console_is_an_attention_notice', 'C2.6': 'a_kept_tree_is_an_attention_notice_with_its_reason'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.7': 'a worktree notice names its path and opens nothing'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
