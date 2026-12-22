#!/usr/bin/env python3
"""Stage 1 of resources-1449-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^refactor\\(proc\\-util\\):\\ one\\ process\\-table\\ reader\\ and\\ one\\ start\\ time\\ on\\ Windows\\ \\(\\#1451\\)'
REPORT = 'docs/plans/resources-1449-b-stage-1-report.md'
FILES = ['crates/ralphy-proc-util/src/process.rs', 'crates/ralphy-proc-util/src/process/windows_buffer.rs', 'crates/ralphy-proc-util/src/process/windows.rs', 'crates/ralphy-proc-util/src/process/tests.rs', 'crates/ralphy-proc-util/tests/fixtures/windows_process_table.bin', 'crates/ralphy-proc-util/src/container.rs', 'crates/ralphy-proc-util/src/container/facts.rs', 'crates/ralphy-proc-util/src/pid.rs', 'crates/ralphy-proc-util/src/lib.rs', 'crates/ralphy-proc-util/Cargo.toml']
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
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target' / 'mac-clippy')
V.run_gate('cargo clippy --target x86_64-apple-darwin -p ralphy-proc-util --locked --all-targets -- -D warnings', timeout=3600)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
V.run_gate('cargo check --workspace --locked --all-targets', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-proc-util --locked --retries 2', expect={'C1.1': 'the_windows_table_parser_reads_a_recorded_buffer', 'C1.2': 'a_truncated_windows_buffer_stops_at_the_last_whole_entry', 'C1.3': 'the_pid_helper_the_facts_and_the_table_agree_on_a_start_time', 'C1.4': 'the_stored_start_value_is_unchanged', 'C1.5': 'the_table_lists_this_process', 'C1.7': 'a_tree_kill_never_ends_the_process_doing_it', 'C1.8': 'parents_names_the_parent_of_this_process'}, timeout=5400)
grep('C1.6', 'CreateToolhelp32Snapshot', ['crates/ralphy-proc-util/src'], want=False)
grep('C1.9', 'MEASURED.*process::table', ['docs/research/host-resources-0107/windows.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
