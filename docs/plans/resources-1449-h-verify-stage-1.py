#!/usr/bin/env python3
"""Stage 1 of resources-1449-h: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ read\\ the\\ listening\\ TCP\\ sockets\\ on\\ Windows\\ and\\ Linux\\ \\(\\#1457\\)'
REPORT = 'docs/plans/resources-1449-h-stage-1-report.md'
FILES = ['crates/ralphy-machine/tests/probe.rs', 'crates/ralphy-machine/src/ports.rs', 'crates/ralphy-machine/src/ports/windows.rs', 'crates/ralphy-machine/src/ports/linux.rs', 'crates/ralphy-machine/src/ports/macos.rs', 'crates/ralphy-machine/src/ports/tests.rs', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-machine/Cargo.toml', 'crates/ralphy-proc-util/src/process.rs', 'Cargo.lock']
GLOBS = ['crates/ralphy-machine/tests/fixtures/ports/**']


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
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C1.1': 'windows_table_gives_each_listener_and_its_reach', 'C1.2': 'a_short_windows_table_gives_no_row', 'C1.3': 'sock_diag_dump_gives_each_listener_and_its_unit', 'C1.4': 'a_truncated_sock_diag_message_stops_the_parse', 'C1.5': 'a_kernel_without_cgroup_id_gives_an_unknown_owner', 'C1.6': 'only_own_user_sockets_get_a_pid'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-proc-util --locked --retries 2', expect={'C1.7': 'a_socket_fd_link_gives_its_inode'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
