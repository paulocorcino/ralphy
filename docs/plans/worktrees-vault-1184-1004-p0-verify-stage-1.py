#!/usr/bin/env python3
"""Stage 1 of worktrees-vault-1184-1004-p0: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^refactor\\(daemon\\):\\ the\\ verb\\ registry\\ and\\ the\\ attention\\ kinds\\ get\\ their\\ own\\ modules'
REPORT = 'docs/plans/worktrees-vault-1184-1004-p0-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/dispatch.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/xtask/tests/ui_contract/shared_replies.rs',
    'crates/xtask/tests/ui_contract/reply_fields.rs',
    'crates/xtask/tests/ratchets/failure_cli_text_verbs.rs',
    'crates/xtask/src/asset_pins.rs',
    'crates/ralphy-daemon/assets/ui/wb-attention.ts',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'changelog.d/verb-registry-room.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.3': 'from_query_accepts_only_the_blessed_verbs', 'C1.5': 'verb_effect_classes'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked', expect={'C1.4': 'message_type_scan_finds_verbs_routes_and_pushes'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.7': "a click on a row does the action of its kind, and a finished run's does nothing", 'C1.8': 'the dot of a row says its kind'}, timeout=5400)
grep('C1.1', 'pub fn from_query\\(value: &str\\) -> Option<Verb>', ['crates/ralphy-daemon/src/dispatch/verb.rs'], want=True)
grep('C1.2', 'fn from_query\\(', ['crates/ralphy-daemon/src/dispatch.rs'], want=False)
grep('C1.6', 'export (function|const) (kindText|actionOf|dotOf)', ['crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
