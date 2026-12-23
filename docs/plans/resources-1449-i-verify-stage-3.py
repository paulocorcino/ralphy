#!/usr/bin/env python3
"""Stage 3 of resources-1449-i: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ read\\ NVIDIA\\ and\\ AMD\\ GPUs\\ on\\ Linux\\ \\(\\#1458\\)'
REPORT = 'docs/plans/resources-1449-i-stage-3-report.md'
FILES = ['crates/ralphy-machine/tests/probe.rs', 'crates/ralphy-machine/src/gpu/linux.rs', 'crates/ralphy-machine/src/gpu/linux_tests.rs']
GLOBS = ['crates/ralphy-machine/tests/fixtures/gpu/linux/**']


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
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C3.1': 'nvml_loads_from_absolute_system_paths_only', 'C3.2': 'an_nvml_sample_gives_busy_and_memory', 'C3.3': 'amd_sysfs_gives_busy_and_vram', 'C3.4': 'an_intel_card_alone_gives_no_gpu', 'C3.5': 'an_unreadable_busy_value_is_unknown'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
