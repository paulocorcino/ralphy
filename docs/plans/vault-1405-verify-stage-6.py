#!/usr/bin/env python3
"""Stage 6 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = "^feat\\(vault\\):\\ ralphy\\ vault\\ shell\\ opens\\ the\\ operator's\\ shell\\ with\\ a\\ profile"
REPORT = 'docs/plans/vault-1405-stage-6-report.md'
FILES = [
    'crates/ralphy-proc-util/src/shell.rs',
    'crates/ralphy-proc-util/src/lib.rs',
    'crates/ralphy-daemon/src/session/spec/console.rs',
    'crates/ralphy-cli/Cargo.toml',
    'Cargo.lock',
    'crates/ralphy-cli/src/vault.rs',
    'crates/ralphy-cli/src/vault/shell.rs',
    'crates/ralphy-cli/src/vault/run.rs',
    'crates/ralphy-cli/tests/verbs/vault_cli_shell.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'crates/ralphy-daemon/src/vault/uses.rs',
    'crates/ralphy-daemon/src/vault/verbs/cli.rs',
    'crates/ralphy-daemon/src/vault/tests/cli_profiles.rs',
    'crates/ralphy-daemon/assets/ui/wb-vault-uses.ts',
    'crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs',
    'docs/vault.md',
    'changelog.d/1412.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked --retries 2', expect={'C6.1': 'shell_with_stdin_that_is_not_a_terminal_fails_with_the_advice', 'C6.2': 'shell_on_a_terminal_starts_the_shell_with_the_variables', 'C6.3': 'the_first_line_of_shell_names_the_variables_and_no_value'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C6.4': 'each_shell_is_recorded_as_a_use_with_its_profile'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C6.5': 'a shell use shows in the record of uses with its profile'}, timeout=1800)
grep('C6.6', 'fn default_shell', ['crates/ralphy-daemon/src/session/spec/console.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
