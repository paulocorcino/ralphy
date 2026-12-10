#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-t2: scope, stage gates and proofs. Run it from the phase tree's root."""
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
SUBJECT = '^feat\\(tray\\):\\ quit\\ asks\\ in\\ a\\ native\\ dialog\\ when\\ consoles\\ are\\ open'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t2-stage-1-report.md'
FILES = [
    'crates/ralphy-tray/src/controller.rs',
    'crates/ralphy-tray/src/controller/tests.rs',
    'crates/ralphy-tray/src/dialog.rs',
    'crates/ralphy-tray/src/dialog/tests.rs',
    'crates/ralphy-tray/src/shell.rs',
    'crates/ralphy-tray/src/lib.rs',
    'crates/ralphy-tray/Cargo.toml',
    'crates/ralphy-cli/src/tray.rs',
    'crates/ralphy-cli/src/tray/tests.rs',
    'Cargo.lock',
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
V.run_gate('cargo clippy -p ralphy-tray --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings', timeout=3600)
V.run_gate('cargo clippy -p ralphy-tray --locked --target aarch64-apple-darwin --all-targets -- -D warnings', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-tray --locked --no-fail-fast', expect={'C1.1': 'quit_with_open_consoles_asks_first', 'C1.2': 'a_no_answer_changes_nothing', 'C1.3': 'a_yes_answer_stops_closes_and_exits', 'C1.4': 'quit_with_no_console_does_not_ask', 'C1.5': 'without_a_dialog_quit_is_disabled_while_consoles_are_open', 'C1.6': 'the_quit_question_names_the_open_consoles', 'C1.7': 'linux_asks_with_zenity_or_kdialog', 'C1.8': 'with_neither_program_there_is_no_dialog'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C1.9': 'the_tray_reads_the_open_consoles_from_their_owner', 'C1.10': 'a_confirmed_quit_stops_a_daemon_with_open_consoles'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
