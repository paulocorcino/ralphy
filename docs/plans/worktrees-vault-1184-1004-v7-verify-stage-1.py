#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v7: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ verbs\\ of\\ the\\ CLI\\ and\\ the\\ record\\ of\\ uses'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v7-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/access.rs',
    'crates/ralphy-daemon/src/vault/verbs/cli.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/locate.rs',
    'crates/ralphy-daemon/src/vault/uses.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/tests.rs',
    'crates/ralphy-daemon/src/vault/tests/cli.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
    'crates/ralphy-daemon/assets/ui/wb-vault-uses.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_bearer_caller_reaches_the_cli_verbs_only', 'C1.2': 'list_and_show_never_carry_a_hidden_value', 'C1.3': 'env_names_follow_secret_underscore_field_in_upper_case', 'C1.4': 'a_field_s_own_variable_name_wins', 'C1.5': 'two_fields_with_one_variable_name_fail_naming_both', 'C1.6': 'each_env_and_set_is_recorded_without_the_environment', 'C1.7': 'a_folder_outside_every_checkout_is_refused', 'C1.8': 'a_closed_vault_fails_every_cli_verb_with_the_open_it_message'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.9': 'the record of uses shows secret program time and origin'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
