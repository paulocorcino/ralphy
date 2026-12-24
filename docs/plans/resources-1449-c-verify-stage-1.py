#!/usr/bin/env python3
"""Stage 1 of resources-1449-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ the\\ ralphy\\-machine\\ crate\\ reads\\ CPU\\ and\\ memory\\ \\(\\#1452\\)'
REPORT = 'docs/plans/resources-1449-c-stage-1-report.md'
FILES = ['crates/ralphy-machine/Cargo.toml', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-machine/src/cpu.rs', 'crates/ralphy-machine/src/memory.rs', 'crates/ralphy-machine/tests/readings.rs', 'crates/ralphy-machine/tests/probe.rs', 'Cargo.toml', 'Cargo.lock', 'deny.toml', 'crates/xtask/tests/crate_dependencies.rs', 'crates/xtask/tests/ratchets/machine_reads.rs', 'crates/xtask/tests/ratchets/main.rs', 'crates/xtask/tests/ratchets/skipped_tests.rs', 'docs/ARCHITECTURE.md']
GLOBS = ['crates/ralphy-machine/src/parse/*', 'crates/ralphy-machine/src/sys/*', 'crates/ralphy-machine/tests/fixtures/**']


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
V.run_gate('cargo deny check bans', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C1.1': 'linux_cpu_busy_share_of_two_readings', 'C1.2': 'windows_memory_and_commit_from_recorded_values', 'C1.3': 'meminfo_without_available_is_unknown', 'C1.4': 'macos_memory_and_swap_from_recorded_values', 'C1.5': 'the_first_reading_has_no_cpu_rate'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked --retries 2', expect={'C1.6': 'each_forbidden_edge_is_reported', 'C1.7': 'the_machine_crate_spawns_nothing_and_reads_no_command_line'}, timeout=5400)
grep('C1.8', 'crate = "sysinfo"', ['deny.toml'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
