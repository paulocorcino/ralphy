#!/usr/bin/env python3
"""Stage 6 of epics-1271-1220-1116-1232-t1: scope, stage gates and proofs. Run it from the phase tree's root."""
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
WSL_TARGET = '$HOME/ralphy-target-wsl-t1'
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ tray\\ wires\\ the\\ tray\\ to\\ the\\ owners\\ of\\ each\\ fact'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-t1-stage-6-report.md'
FILES = [
    'crates/ralphy-cli/src/cli.rs',
    'crates/ralphy-cli/src/cli/run_args.rs',
    'crates/ralphy-cli/src/main.rs',
    'crates/ralphy-cli/src/tests.rs',
    'crates/ralphy-cli/src/tray.rs',
    'crates/ralphy-cli/src/tray/tests.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/Cargo.toml',
    'crates/ralphy-cli/tests/verbs/tray.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked --no-fail-fast', expect={'C6.1': 'the_tray_starts_the_daemon_from_the_installed_path', 'C6.2': 'the_tray_does_not_stop_a_daemon_with_open_consoles', 'C6.3': 'tray_over_ssh_exits_1_and_names_ralphy_daemon', 'C6.4': 'no_help_text_cites_an_adr', 'C6.5': 'the_tray_opens_the_address_daemon_status_prints'}, timeout=5400)
grep('C6.6', 'RALPHY_SPIKE|tray_spike', ['crates/'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
