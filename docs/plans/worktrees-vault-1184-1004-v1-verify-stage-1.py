#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-v1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ vault\\ file\\ format,\\ on\\ the\\ age\\ library'
REPORT = 'docs/plans/worktrees-vault-1184-1004-v1-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/Cargo.toml',
    'Cargo.lock',
    'deny.toml',
    'docs/adr/0072-the-security-model.md',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/format.rs',
    'crates/ralphy-daemon/src/vault/body.rs',
    'crates/ralphy-daemon/src/vault/tests.rs',
    'crates/ralphy-daemon/tests/fixtures/vault/v1.ralphy.vault',
    '.gitattributes',
    'docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md',
    'docs/design-system/icon.md',
    'docs/design-system/modal.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.3': 'a_vault_round_trips_with_its_password', 'C1.4': 'a_wrong_password_does_not_open_the_vault', 'C1.5': 'a_password_of_14_characters_is_refused', 'C1.6': 'the_committed_fixture_vault_still_decrypts', 'C1.7': 'the_header_holds_only_the_format_version', 'C1.8': 'a_password_change_keeps_the_body_readable'}, timeout=5400)
V.run_gate('cargo deny --locked check bans licenses sources', timeout=5400, gate='C1.1', _proof=True)
V.run_gate('python -c "import sys; sys.exit(0 if open(\'deny.toml\').read().count(\'{ crate =\') == 29 else 1)"', timeout=5400, gate='C1.2', _proof=True)
grep('C1.9', 'Amendment 2026-12', ['docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md'], want=True)
grep('C1.10', '(?i)vault', ['docs/design-system/modal.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
