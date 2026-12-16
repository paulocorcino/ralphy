#!/usr/bin/env python3
"""Stage 3 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(attention\\):\\ a\\ vault\\ that\\ is\\ only\\ on\\ this\\ computer\\ raises\\ a\\ request'
REPORT = 'docs/plans/vault-1405-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending.rs',
    'crates/ralphy-daemon/src/vault/cloud/pending/only_here_tests.rs',
    'crates/ralphy-daemon/src/attention/cloud.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/telegram.rs',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/ui-tests/fixtures/api-attention--vault-only-here.json',
    'crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs',
    'changelog.d/1409.md',
]


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        p = TREE / rel
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


V.assert_clean_tree()
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C3.1': 'a_vault_with_the_cloud_space_off_raises_the_only_here_request', 'C3.2': 'a_vault_excluded_from_the_cloud_space_raises_the_only_here_request', 'C3.3': 'a_successful_send_ends_the_only_here_request', 'C3.4': 'a_dismissed_only_here_request_stays_dismissed_after_a_restart', 'C3.5': 'a_vault_with_a_cloud_copy_raises_no_only_here_request', 'C3.6': 'the_only_here_request_sends_no_telegram_message'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.7': 'the only-here request names the project and opens the vault modal'}, timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
