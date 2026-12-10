#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ keeps\\ files\\ outside\\ the\\ checkout'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v6-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/outside.rs',
    'crates/ralphy-daemon/src/vault/capture.rs',
    'crates/ralphy-daemon/src/vault/verbs/entries.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/routes/ws_command/registry_verbs.rs',
    'crates/ralphy-daemon/src/vault/tests/outside.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'an_outside_file_is_added_with_its_absolute_path', 'C1.2': 'a_change_to_an_outside_file_gives_a_version', 'C1.3': 'the_watch_on_an_outside_file_survives_a_daemon_restart', 'C1.4': 'an_outside_entry_restores_to_its_path_owner_only', 'C1.5': 'adding_an_outside_file_is_refused_to_a_bearer_caller', 'C1.6': 'dir_list_lists_files_only_when_asked'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
