#!/usr/bin/env python3
"""Stage 2 of resources-1449-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ short\\ memory\\ and\\ a\\ nearly\\ full\\ disk\\ open\\ attention\\ requests\\ \\(\\#1454\\)'
REPORT = 'docs/plans/resources-1449-e-stage-2-report.md'
FILES = ['crates/ralphy-daemon/ui-tests/shared-replies.test.mjs', 'crates/ralphy-daemon/src/machine/warnings.rs', 'crates/ralphy-daemon/src/machine/warnings/tests.rs', 'crates/ralphy-daemon/src/machine.rs', 'crates/ralphy-daemon/src/attention.rs', 'crates/ralphy-daemon/src/attention/telegram.rs', 'crates/ralphy-daemon/src/attention/telegram/tests.rs', 'crates/ralphy-daemon/src/attention/telegram/peer_tests.rs', 'crates/ralphy-daemon/src/attention/tests.rs', 'crates/ralphy-daemon/src/routes/api_attention/tests.rs', 'crates/ralphy-daemon/ui-tests/fixtures/api-attention--memory-short.json', 'crates/ralphy-daemon/ui-tests/fixtures/api-attention--disk-nearly-full.json', 'changelog.d/1454.md']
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'memory_short_for_thirty_seconds_opens_a_request', 'C2.2': 'the_memory_request_ends_only_when_the_level_is_normal', 'C2.3': 'a_disk_opens_a_request_under_five_percent_and_five_gb', 'C2.4': 'a_disk_request_ends_above_ten_percent_or_ten_gb', 'C2.5': 'dismissing_a_machine_request_is_refused', 'C2.6': 'a_machine_request_sends_the_machine_and_the_resource', 'C2.7': 'a_peer_memory_request_is_sent_with_the_peer_machine_name', 'C2.8': 'a_peer_machine_request_reaches_the_main_list', 'C2.9': 'the_attention_reply_of_a_machine_request_keeps_its_fields', 'C2.10': 'the_disk_check_runs_every_minute_with_no_reader'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
