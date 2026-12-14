#!/usr/bin/env python3
"""Stage 2 of cloud-storage-1324-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ header\\ carries\\ the\\ vault\\ id'
REPORT = 'docs/plans/cloud-storage-1324-a-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/tests/fixtures/vault-v1.vault',
    'crates/ralphy-daemon/Cargo.toml',
    'Cargo.lock',
    'crates/ralphy-daemon/src/vault/format.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
    'crates/ralphy-daemon/src/vault/tests/keystore.rs',
    'crates/ralphy-daemon/src/vault/tests/header.rs',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(a_version_1_vault_opens)|test(the_next_write_gives_version_2_and_keeps_its_id)|test(a_header_with_a_bad_vault_id_is_not_a_vault)|test(the_vault_id_is_read_without_the_password)|test(a_password_change_keeps_the_vault_id)'", expect={'C2.1': 'a_version_1_vault_opens', 'C2.2': 'the_next_write_gives_version_2_and_keeps_its_id', 'C2.3': 'a_header_with_a_bad_vault_id_is_not_a_vault', 'C2.4': 'the_vault_id_is_read_without_the_password', 'C2.5': 'a_password_change_keeps_the_vault_id'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
