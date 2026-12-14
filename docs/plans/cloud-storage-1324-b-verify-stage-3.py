#!/usr/bin/env python3
"""Stage 3 of cloud-storage-1324-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ connect\\ cloud\\ storage\\ from\\ the\\ daemon\\ and\\ its\\ peers'
REPORT = 'docs/plans/cloud-storage-1324-b-stage-3-report.md'
FILES = [
    'crates/ralphy-cli/Cargo.toml',
    'Cargo.lock',
    'crates/ralphy-cli/src/daemon/cloud.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/peer.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs',
    'crates/ralphy-daemon/tests/cloud_storage_peer.rs',
    '.github/workflows/release.yml',
    'docs/BUILDING.md',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(without_a_provider_cloud_storage_says_so)|test(connect_then_state_gives_the_account)|test(a_peer_connect_runs_on_the_peer)|test(cloud_storage_routes_need_a_login)|test(the_daily_task_keeps_the_token_fresh)'", expect={'C3.1': 'without_a_provider_cloud_storage_says_so', 'C3.2': 'connect_then_state_gives_the_account', 'C3.3': 'a_peer_connect_runs_on_the_peer', 'C3.4': 'cloud_storage_routes_need_a_login', 'C3.5': 'the_daily_task_keeps_the_token_fresh'}, timeout=5400)
V.run_proofs("cargo nextest run -p xtask --locked -E 'test(core_and_adapters_keep_their_dependency_edges)'", expect={'C3.7': 'core_and_adapters_keep_their_dependency_edges'}, timeout=5400)
grep('C3.6', 'RALPHY_GDRIVE_CLIENT_SECRET: \\$\\{\\{ secrets\\.RALPHY_GDRIVE_CLIENT_SECRET', ['.github/workflows/release.yml'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
