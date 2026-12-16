#!/usr/bin/env python3
"""Stage 4 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(vault\\):\\ vault\\ profiles,\\ run\\ with\\ no\\ \\-\\-secret,\\ \\-\\-dry\\-run\\ and\\ \\-\\-in'
REPORT = 'docs/plans/vault-1405-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/tests/cli.rs',
    'crates/ralphy-daemon/src/vault/tests/cli_env.rs',
    'crates/ralphy-cli/tests/verbs/vault_cli.rs',
    'crates/ralphy-cli/tests/verbs/vault_cli_run.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'crates/ralphy-daemon/src/vault/body.rs',
    'crates/ralphy-daemon/src/vault/secrets.rs',
    'crates/ralphy-daemon/src/vault/verbs/secrets.rs',
    'crates/ralphy-daemon/src/vault/verbs/cli.rs',
    'crates/ralphy-daemon/src/vault/uses.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/locate.rs',
    'crates/ralphy-daemon/src/wording.rs',
    'assets/wording/daemon.json',
    'crates/ralphy-daemon/src/vault/tests.rs',
    'crates/ralphy-daemon/src/vault/tests/cli_profiles.rs',
    'crates/ralphy-daemon/src/vault/tests/conflict.rs',
    'crates/ralphy-daemon/src/vault/tests/password.rs',
    'crates/ralphy-daemon/src/tests/vault_profiles_access.rs',
    'crates/ralphy-daemon/src/tests.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/vault.secrets.json',
    'crates/ralphy-cli/src/vault.rs',
    'crates/ralphy-cli/src/vault/run.rs',
    'crates/ralphy-cli/src/vault/client.rs',
    'docs/vault.md',
    'changelog.d/1410.md',
    'changelog.d/1413.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C4.1': 'a_body_with_profiles_reads_back_and_one_without_reads_as_empty', 'C4.2': 'a_bearer_cannot_change_the_profiles_of_a_secret', 'C4.3': 'the_operator_saves_the_profiles_of_a_secret', 'C4.4': 'a_profile_name_outside_the_rule_is_refused', 'C4.5': 'env_with_no_flag_gives_the_dev_secrets_only', 'C4.6': 'env_with_a_profile_and_a_secret_gives_the_union', 'C4.7': 'a_collision_in_a_profile_fails_before_any_record', 'C4.8': 'a_dry_run_gives_names_and_sources_and_records_no_use', 'C4.9': 'the_record_of_use_carries_the_profile_and_both_folders', 'C4.10': 'in_from_a_registered_folder_reaches_the_other_vault', 'C4.11': 'in_from_an_agent_worktree_is_refused', 'C4.12': 'in_outside_every_registered_project_fails_as_the_current_directory_does'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked --retries 2', expect={'C4.13': 'run_with_no_flag_gives_the_child_the_dev_secrets_only', 'C4.14': 'run_with_a_collision_fails_before_the_child_starts', 'C4.15': 'dry_run_prints_names_and_sources_and_no_value'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
