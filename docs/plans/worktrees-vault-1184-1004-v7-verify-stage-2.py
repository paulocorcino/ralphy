#!/usr/bin/env python3
"""Stage 2 of worktrees-vault-1184-1004-v7: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ vault\\ and\\ the\\ masking\\ of\\ vault\\ run'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v7-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/vault.rs',
    'crates/ralphy-cli/src/vault/client.rs',
    'crates/ralphy-cli/src/vault/run.rs',
    'crates/ralphy-cli/src/cli.rs',
    'crates/ralphy-cli/src/main.rs',
    'crates/ralphy-cli/src/bin/vault_env_test_child.rs',
    'crates/ralphy-cli/Cargo.toml',
    'crates/ralphy-cli/tests/verbs/vault_cli.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'docs/vault.md',
    'changelog.d/1045.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'run_masks_every_hidden_value_in_the_child_output', 'C2.2': 'a_value_split_across_two_reads_is_masked', 'C2.3': 'run_with_no_secret_is_refused', 'C2.4': 'run_returns_the_exit_code_of_the_command', 'C2.5': 'set_reads_the_value_from_stdin_and_refuses_it_as_an_argument', 'C2.6': 'every_command_fails_without_a_prompt_when_the_vault_is_closed', 'C2.7': 'a_command_outside_a_checkout_does_not_reach_the_vault', 'C2.8': 'the_hidden_value_is_in_no_log_line_or_record_of_use'}, timeout=5400)
grep('C2.9', '"[^"\\n]*ADR-[0-9]|^\\s*///.*ADR-', ['crates/ralphy-cli/src/vault.rs', 'crates/ralphy-cli/src/vault/'], want=False)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.10', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
