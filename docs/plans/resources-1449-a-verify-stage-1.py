#!/usr/bin/env python3
"""Stage 1 of resources-1449-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^refactor\\(daemon\\):\\ the\\ sampler\\ holds\\ one\\ interval\\ per\\ metric\\ \\(\\#1450\\)'
REPORT = 'docs/plans/resources-1449-a-stage-1-report.md'
FILES = ['crates/ralphy-daemon/src/sampler.rs', 'crates/ralphy-daemon/src/sampler/tests.rs', 'crates/ralphy-daemon/src/lib.rs', 'crates/ralphy-daemon/src/process_registry.rs', 'crates/ralphy-daemon/src/process_registry/observers.rs', 'crates/ralphy-daemon/src/process_registry/tests.rs', 'changelog.d/1450.md']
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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'no_hold_reads_nothing', 'C1.2': 'each_metric_runs_at_its_own_interval', 'C1.3': 'a_metric_runs_at_its_smallest_held_interval', 'C1.4': 'a_permanent_hold_runs_with_no_reader', 'C1.5': 'the_last_dropped_hold_stops_the_reads', 'C1.6': 'each_registry_metric_runs_at_its_own_interval', 'C1.7': 'the_survey_holds_an_observer_while_on', 'C1.8': 'the_first_observer_starts_sampling_and_the_last_stops_it'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
