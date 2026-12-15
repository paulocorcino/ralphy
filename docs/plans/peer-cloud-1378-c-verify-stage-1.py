#!/usr/bin/env python3
"""Stage 1 of peer-cloud-1378-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ Peers\\ section\\ under\\ the\\ cloud\\ storage\\ connection'
REPORT = 'docs/plans/peer-cloud-1378-c-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-space.json',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts',
    'crates/ralphy-daemon/assets/ui/wb-cloud-peers.ts',
    'crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/wb-settings.ts',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'crates/ralphy-daemon/ui-tests/wb-cloud-peers.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/DESIGN-SYSTEM.md',
    'changelog.d/1381.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'each_peer_cloud_state_has_its_row', 'C1.2': 'the_switch_of_a_peer_is_written_on_the_peer', 'C1.3': 'a_switch_for_an_unknown_peer_is_not_found'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.4': 'the peers section shows each peer state', 'C1.5': 'the switch of a peer posts its daemon id'}, timeout=1800)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=1800, gate='C1.6', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
