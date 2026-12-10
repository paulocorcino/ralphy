#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-w2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ the\\ guard\\ judges\\ git\\ worktree\\ by\\ subcommand\\ and\\ answers\\ codex'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w2-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/guard.rs',
    'crates/ralphy-cli/src/guard/answer.rs',
    'crates/ralphy-cli/src/guard/codex.rs',
    'crates/ralphy-cli/src/guard/rules.rs',
    'crates/ralphy-cli/src/guard/worktree.rs',
    'crates/ralphy-cli/src/cli/hook.rs',
    'crates/ralphy-cli/src/guard/tests.rs',
    'crates/ralphy-cli/src/guard/tests/worktree.rs',
    'crates/ralphy-agent-claude/src/settings.rs',
    'crates/ralphy-agent-claude/src/settings/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'git_worktree_is_judged_by_subcommand', 'C2.2': 'add_outside_is_allowed_when_the_repo_setting_is_on', 'C2.3': 'enter_worktree_is_allowed', 'C2.5': 'the_codex_answer_blocks_with_json_and_exit_zero', 'C2.6': 'the_workflow_rules_are_the_four_the_adr_names'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-agent-claude --locked', expect={'C2.4': 'the_guard_matcher_names_enter_worktree'}, timeout=5400)
grep('C2.7', 'offer no `PreToolUse` equivalent', ['crates/ralphy-cli/src/guard.rs', 'crates/ralphy-cli/src/guard/answer.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
