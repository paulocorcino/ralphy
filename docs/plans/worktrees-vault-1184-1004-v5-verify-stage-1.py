#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v5: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ password\\ check\\ every\\ 14\\ days\\ and\\ the\\ password\\ change'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v5-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/password.rs',
    'crates/ralphy-daemon/src/vault/verbs/password.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/keystore.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/tick.rs',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/src/vault/tests/password.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_reminder_shows_after_14_days_and_not_before', 'C1.2': 'a_right_answer_resets_the_date', 'C1.3': 'a_wrong_answer_warns_and_keeps_the_vault_open', 'C1.4': 'after_a_password_change_the_old_password_fails_and_the_new_one_opens', 'C1.5': 'a_password_change_keeps_every_entry_and_secret', 'C1.6': 'a_new_password_under_15_characters_is_refused', 'C1.7': 'password_verbs_are_refused_on_a_forwarded_request'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
