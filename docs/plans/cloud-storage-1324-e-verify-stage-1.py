#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ list\\ cloud\\ copies\\ and\\ install\\ one\\ into\\ a\\ checkout'
REPORT = 'docs/plans/cloud-storage-1324-e-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud/copies.rs',
    'crates/ralphy-daemon/src/vault/cloud/install.rs',
    'crates/ralphy-daemon/src/vault/cloud/install/tests.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(the_list_shows_copies_of_every_daemon)|test(install_keeps_the_old_vault_as_a_dated_backup)|test(install_into_another_project_opens_with_its_own_password)|test(an_older_version_can_be_installed)|test(install_refuses_bytes_that_are_not_a_vault)|test(install_needs_a_registered_checkout)|test(a_bearer_cannot_install_a_cloud_copy)'", expect={'C1.1': 'the_list_shows_copies_of_every_daemon', 'C1.2': 'install_keeps_the_old_vault_as_a_dated_backup', 'C1.3': 'install_into_another_project_opens_with_its_own_password', 'C1.4': 'an_older_version_can_be_installed', 'C1.5': 'install_refuses_bytes_that_are_not_a_vault', 'C1.6': 'install_needs_a_registered_checkout', 'C1.7': 'a_bearer_cannot_install_a_cloud_copy'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
