#!/usr/bin/env python3
"""Stage 7 of vault-1405: scope, stage gates and proofs. Run it from the run tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ vault\\ profile\\ chips,\\ the\\ collision\\ line\\ and\\ the\\ Command\\ panel'
REPORT = 'docs/plans/vault-1405-stage-7-report.md'
FILES = [
    'docs/DESIGN-SYSTEM.md',
    'crates/ralphy-daemon/assets/ui/styles/08-modals.css',
    'crates/ralphy-daemon/assets/ui/wb-vault-profiles.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-command.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/ui-tests/wb-vault-profiles.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-vault-command.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'changelog.d/1411.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C7.1': 'each secret shows its profiles as chips, or a dashed No profile chip', 'C7.2': 'the profile menu saves a profile, and New profile adds one', 'C7.3': 'dev is always in the profile menu', 'C7.4': 'the collision line shows on the second secret only', 'C7.5': 'the command panel follows the selected profile and copy writes the command', 'C7.6': 'the command panel lists the variables of the selected profile', 'C7.7': 'the console row opens a console that starts in vault shell with the profile'}, timeout=1800)
grep('C7.8', 'vault-profile-chip|vault-command', ['docs/DESIGN-SYSTEM.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
