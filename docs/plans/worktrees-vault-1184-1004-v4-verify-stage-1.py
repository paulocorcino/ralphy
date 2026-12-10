#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ vault\\ secrets\\ with\\ text\\ and\\ hidden\\ fields'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v4-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/secrets.rs',
    'crates/ralphy-daemon/src/vault/verbs/secrets.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/vault/tests/secrets.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_new_secret_starts_with_one_hidden_field_named_value', 'C1.2': 'a_field_keeps_ten_earlier_values', 'C1.3': 'two_fields_of_one_secret_cannot_share_a_variable_name', 'C1.4': 'secrets_survive_a_daemon_restart', 'C1.5': 'the_list_of_secrets_carries_no_hidden_value', 'C1.6': 'reveal_is_refused_to_a_bearer_caller', 'C1.7': 'no_log_line_or_audit_record_carries_a_secret_value'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
