#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-v3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ vault\\ merge\\ conflict\\ picks\\ one\\ whole\\ side'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v3-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/conflict.rs',
    'crates/ralphy-daemon/src/vault/verbs/conflict.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/keystore.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-git-read/src/lib.rs',
    'crates/ralphy-daemon/src/vault/tests/conflict.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'an_unmerged_vault_offers_two_sides', 'C2.2': 'picking_a_side_writes_it_and_recaptures_changed_files', 'C2.3': 'the_other_side_is_kept_owner_only', 'C2.4': 'an_item_only_in_the_other_side_can_be_copied_in', 'C2.5': 'a_picked_side_with_another_identity_closes_the_vault', 'C2.6': 'the_old_identity_is_deleted_after_the_password_opens_the_side', 'C2.7': 'discard_removes_the_kept_side'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
