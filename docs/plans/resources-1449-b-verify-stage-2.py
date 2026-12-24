#!/usr/bin/env python3
"""Stage 2 of resources-1449-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^refactor\\(proc\\-util\\):\\ one\\ process\\-table\\ reader\\ on\\ Linux\\ and\\ macOS,\\ with\\ its\\ ratchets\\ \\(\\#1451\\)'
REPORT = 'docs/plans/resources-1449-b-stage-2-report.md'
FILES = ['crates/ralphy-proc-util/src/process.rs', 'crates/ralphy-proc-util/src/process/proc_dir.rs', 'crates/ralphy-proc-util/src/process/macos.rs', 'crates/ralphy-proc-util/src/process/unix_tests.rs', 'crates/ralphy-proc-util/src/container/facts.rs', 'crates/ralphy-proc-util/src/container/facts/macos.rs', 'crates/ralphy-proc-util/src/container/stat.rs', 'crates/ralphy-proc-util/src/container/group.rs', 'crates/xtask/tests/ratchets/process_walk.rs', 'crates/xtask/tests/ratchets/main.rs', 'changelog.d/1451.md']
GLOBS = ['crates/ralphy-proc-util/tests/fixtures/proc_tree/**']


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
V.run_gate('cargo clippy --target x86_64-apple-darwin -p ralphy-proc-util --locked --all-targets -- -D warnings', timeout=3600)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
V.run_gate('cargo check --workspace --locked --all-targets', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-proc-util --locked --retries 2', expect={'C2.1': 'the_proc_dir_reader_reads_a_recorded_tree', 'C2.2': 'an_unreadable_io_file_gives_unknown_io', 'C2.3': 'a_macos_process_of_another_user_has_unknown_facts'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked --retries 2', expect={'C2.4': 'the_process_table_is_walked_only_in_the_process_module', 'C2.5': 'the_walk_scan_sees_toolhelp_and_a_proc_walk', 'C2.6': 'no_command_line_or_environment_is_read', 'C2.7': 'the_command_line_scan_sees_each_word'}, timeout=5400)
grep('C2.8', 'read_dir\\("/proc"\\)', ['crates/ralphy-proc-util/src/container/group.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
