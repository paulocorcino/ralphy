#!/usr/bin/env python3
"""Stage 1 of resources-1449-g: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ which\\ console,\\ container\\ or\\ service\\ a\\ process\\ belongs\\ to\\ \\(\\#1456\\)'
REPORT = 'docs/plans/resources-1449-g-stage-1-report.md'
FILES = ['crates/ralphy-machine/tests/probe.rs', 'crates/ralphy-daemon/src/process_registry/rows.rs', 'crates/ralphy-daemon/src/process_registry.rs', 'crates/ralphy-daemon/src/process_registry/holder_tests.rs', 'crates/ralphy-machine/src/cgroup.rs', 'crates/ralphy-machine/src/services.rs', 'crates/ralphy-machine/src/owner.rs', 'crates/ralphy-machine/src/belongs_tests.rs', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-machine/Cargo.toml', 'crates/ralphy-daemon/src/machine/belongs.rs', 'crates/ralphy-daemon/src/machine/belongs_tests.rs', 'crates/ralphy-daemon/src/machine.rs']
GLOBS = ['crates/ralphy-machine/tests/fixtures/belongs/**']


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
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C1.3': 'a_cgroup_text_names_its_container_or_unit', 'C1.4': 'the_windows_services_are_listed_by_pid', 'C1.5': 'a_macos_coalition_names_its_leader'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'the_registry_names_the_console_of_a_process', 'C1.2': 'a_reused_pid_with_another_start_has_no_console', 'C1.6': 'belongs_to_ranks_console_container_service'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
