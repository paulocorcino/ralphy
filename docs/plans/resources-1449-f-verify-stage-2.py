#!/usr/bin/env python3
"""Stage 2 of resources-1449-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(machine\\):\\ disks\\ and\\ network\\ interfaces\\ on\\ three\\ systems\\ \\(\\#1455\\)'
REPORT = 'docs/plans/resources-1449-f-stage-2-report.md'
FILES = ['crates/ralphy-machine/tests/probe.rs', 'crates/ralphy-machine/src/disks.rs', 'crates/ralphy-machine/src/disks/tests.rs', 'crates/ralphy-machine/src/network.rs', 'crates/ralphy-machine/src/network/tests.rs', 'crates/ralphy-machine/src/timed.rs', 'crates/ralphy-machine/src/timed/tests.rs', 'crates/ralphy-machine/src/uptime.rs', 'crates/ralphy-machine/src/uptime/tests.rs', 'crates/ralphy-machine/src/lib.rs', 'crates/ralphy-machine/Cargo.toml', 'Cargo.lock', 'deny.toml']
GLOBS = ['crates/ralphy-machine/tests/fixtures/disks/**', 'crates/ralphy-machine/tests/fixtures/network/**']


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
V.run_gate('cargo deny check bans licenses sources', timeout=3600)
V.run_proofs('cargo nextest run -p ralphy-machine --locked --retries 2', expect={'C2.1': 'two_diskstats_readings_give_busy_and_bytes_per_second', 'C2.2': 'two_windows_disk_records_give_busy_and_bytes_per_second', 'C2.3': 'two_macos_disk_statistics_give_bytes_per_second', 'C2.4': 'two_net_dev_readings_give_send_and_receive_rates', 'C2.5': 'the_windows_interface_list_keeps_hardware_interfaces', 'C2.6': 'two_iflist2_readings_give_send_and_receive_rates', 'C2.7': 'a_read_past_its_time_limit_is_unknown', 'C2.8': 'a_counter_that_went_back_gives_no_rate', 'C2.10': 'the_linux_uptime_and_thread_count_are_read_from_proc'}, timeout=5400)
grep('C2.9', 'fn probe_network_on_this_machine', ['crates/ralphy-machine/tests/probe.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
