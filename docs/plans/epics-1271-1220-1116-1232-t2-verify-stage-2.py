#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-t2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
WSL_TREE = '/mnt/' + str(TREE)[0].lower() + str(TREE)[2:].replace('\\', '/')
WSL_TARGET = '$HOME/ralphy-target-wsl-t2'
SUBJECT = '^feat\\(tray\\):\\ the\\ icon\\ stays\\ on\\ the\\ taskbar\\ and\\ the\\ tray\\ follows\\ an\\ update'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t2-stage-2-report.md'
FILES = [
    'crates/ralphy-tray/src/controller.rs',
    'crates/ralphy-tray/src/controller/tests.rs',
    'crates/ralphy-tray/src/promote.rs',
    'crates/ralphy-tray/src/promote/tests.rs',
    'crates/ralphy-tray/src/installed.rs',
    'crates/ralphy-tray/src/installed/tests.rs',
    'crates/ralphy-tray/src/shell.rs',
    'crates/ralphy-tray/src/lib.rs',
    'crates/ralphy-tray/Cargo.toml',
    'crates/ralphy-cli/src/tray.rs',
    'crates/ralphy-cli/tests/verbs/tray.rs',
    'Cargo.lock',
    'changelog.d/1235.md',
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


def wsl(inner: str) -> str:
    return f'wsl -d Ubuntu-22.04 -- bash -lc "cd {WSL_TREE} && CARGO_TARGET_DIR={WSL_TARGET} {inner}"'


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C2.1': 'a_changed_binary_starts_the_tray_again_with_no_window', 'C2.2': 'the_promotion_is_retried_until_the_entry_exists', 'C2.3': 'a_tray_started_again_opens_no_window', 'C2.4': 'an_entry_with_no_value_is_promoted', 'C2.5': 'a_value_the_user_set_is_left', 'C2.6': 'an_entry_for_another_program_is_not_touched', 'C2.7': 'the_path_is_compared_without_case', 'C2.8': 'a_new_file_at_the_installed_path_is_noticed', 'C2.9': 'the_tray_starts_again_from_the_installed_path_with_no_window'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C2.10': 'no_window_is_hidden_from_help'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
