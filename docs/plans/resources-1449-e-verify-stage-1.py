#!/usr/bin/env python3
"""Stage 1 of resources-1449-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ the\\ memory\\ state\\ and\\ the\\ local\\ fixed\\ volumes\\ of\\ a\\ machine\\ \\(\\#1454\\)'
REPORT = 'docs/plans/resources-1449-e-stage-1-report.md'
FILES = ['crates/ralphy-machine/tests/probe.rs', 'crates/ralphy-machine/src/memory_state.rs', 'crates/ralphy-machine/src/memory_state/tests.rs', 'crates/ralphy-machine/src/memory.rs', 'crates/ralphy-machine/src/volumes.rs', 'crates/ralphy-machine/src/volumes/tests.rs', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-machine/Cargo.toml', 'Cargo.lock']
GLOBS = ['crates/ralphy-machine/tests/fixtures/volumes/**']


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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target' / 'mac-clippy')
V.run_gate('cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings', timeout=3600)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C1.1': 'the_windows_memory_state_follows_its_table', 'C1.2': 'the_linux_memory_state_follows_its_table', 'C1.3': 'the_macos_memory_state_follows_the_pressure_level', 'C1.4': 'a_level_is_left_five_points_below_its_limit', 'C1.5': 'the_linux_volume_filter_keeps_local_fixed_volumes', 'C1.6': 'the_windows_volume_filter_keeps_local_fixed_volumes', 'C1.7': 'the_macos_volume_filter_keeps_local_fixed_volumes', 'C1.8': 'a_reading_with_no_total_has_no_memory_state'}, timeout=5400)
grep('C1.9', 'fn probe_local_volumes', ['crates/ralphy-machine/tests/probe.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
