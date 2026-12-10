#!/usr/bin/env python3
"""Stage 3 of worktrees-vault-1184-1004-w2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(adapters\\):\\ codex,\\ opencode\\ and\\ copilot\\ keep\\ agent\\ worktrees\\ inside\\ the\\ project'
REPORT = 'docs/plans/worktrees-vault-1184-1004-w2-stage-3-report.md'
FILES = [
    'crates/ralphy-proc-util/src/hook_form/codex.rs',
    'crates/ralphy-proc-util/src/hook_form.rs',
    'crates/ralphy-agent-codex/src/command.rs',
    'crates/ralphy-agent-codex/src/command/tests.rs',
    'crates/ralphy-agent-opencode/src/command.rs',
    'crates/ralphy-agent-opencode/src/command/tests.rs',
    'crates/ralphy-agent-opencode/src/command/tests/worktree.rs',
    'crates/ralphy-agent-copilot/src/command.rs',
    'crates/ralphy-agent-copilot/src/command/tests.rs',
    'changelog.d/1186.md',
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
V.run_proofs('cargo nextest run -p ralphy-agent-codex --locked', expect={'C3.1': 'a_run_puts_the_guard_on_pre_tool_use', 'C3.2': 'a_project_with_its_own_hooks_gets_no_hook_arguments'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-agent-opencode --locked', expect={'C3.3': 'every_session_denies_the_worktree_commands'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-agent-copilot --locked', expect={'C3.4': 'the_command_never_allows_all_paths'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C3.5', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
