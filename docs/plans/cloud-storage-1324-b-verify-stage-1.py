#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(storage\\-gdrive\\):\\ connect\\ Google\\ Drive\\ with\\ the\\ device\\ flow'
REPORT = 'docs/plans/cloud-storage-1324-b-stage-1-report.md'
FILES = [
    'Cargo.toml',
    'Cargo.lock',
    'crates/ralphy-storage-gdrive/Cargo.toml',
    'crates/ralphy-storage-gdrive/src/lib.rs',
    'crates/ralphy-storage-gdrive/src/device.rs',
    'crates/ralphy-storage-gdrive/src/token.rs',
    'crates/ralphy-storage-gdrive/src/http.rs',
    'crates/ralphy-storage-gdrive/src/tests.rs',
    'crates/ralphy-storage-gdrive/src/tests/fake.rs',
]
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
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs("cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(connect_returns_the_code_and_the_page)|test(a_poll_that_fails_on_the_network_keeps_waiting)|test(an_expired_code_asks_for_a_new_one)|test(a_granted_code_connects_and_writes_the_token)|test(disconnect_revokes_and_forgets_the_token)|test(only_a_loopback_endpoint_may_be_plain_http)|test(the_refresh_token_is_never_shown)|test(the_token_is_refreshed_once_a_month)'", expect={'C1.1': 'connect_returns_the_code_and_the_page', 'C1.2': 'a_poll_that_fails_on_the_network_keeps_waiting', 'C1.3': 'an_expired_code_asks_for_a_new_one', 'C1.4': 'a_granted_code_connects_and_writes_the_token', 'C1.5': 'disconnect_revokes_and_forgets_the_token', 'C1.6': 'only_a_loopback_endpoint_may_be_plain_http', 'C1.7': 'the_refresh_token_is_never_shown', 'C1.8': 'the_token_is_refreshed_once_a_month'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
