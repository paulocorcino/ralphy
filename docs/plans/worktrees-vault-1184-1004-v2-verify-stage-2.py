#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-v2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ captures\\ the\\ files\\ the\\ operator\\ adds'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v2-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/capture.rs',
    'crates/ralphy-daemon/src/vault/verbs/entries.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-git-read/src/lib.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/src/vault/tests/capture.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'one_content_change_gives_one_version_after_the_debounce', 'C2.2': 'a_touch_with_no_content_change_gives_no_version', 'C2.3': 'a_change_while_the_daemon_was_stopped_is_captured_at_start', 'C2.4': 'adding_a_tracked_file_warns_with_add_to_gitignore', 'C2.5': 'an_ignored_vault_file_warns', 'C2.6': 'a_full_vault_is_an_attention_item', 'C2.7': 'no_log_line_of_a_capture_carries_content'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-git-read --locked', expect={'C2.8': 'every_read_is_on_the_read_only_list'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
