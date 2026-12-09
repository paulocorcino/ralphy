#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ a\\ login\\ over\\ plain\\ http\\ on\\ the\\ network\\ shows\\ the\\ risk'
REPORT = 'docs/plans/shared-host-1123-c-stage-1-report.md'
FILES = [
    'docs/DESIGN-SYSTEM.md',
    'crates/ralphy-daemon/src/routes/api_security/session.rs',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/wb-connection-store.ts',
    'crates/ralphy-daemon/assets/ui/wb-login.ts',
    'crates/ralphy-daemon/assets/ui/wb-login.part.html',
    'crates/ralphy-daemon/ui-tests/wb-login.test.mjs',
    'crates/ralphy-daemon/tests/plain_http_login.rs',
    'changelog.d/1126.md',
]
GLOBS = []


def grep(cid: str, pattern: str, rel, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    rels = [rel] if isinstance(rel, str) else rel
    paths = [p for r in rels for p in (sorted(TREE.glob(r)) if any(c in r for c in '*?[') else [TREE / r])]
    for p in paths:
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rel}: {hits[:5] or "no match"}')


def touched_by_globs() -> list[str]:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_commit_present('^docs\\(design-system\\): add the plain-http warning line')
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.2': 'the_session_reply_flags_plain_http_on_the_network', 'C1.3': 'an_https_request_is_not_plain_http', 'C1.4': 'a_loopback_request_is_not_plain_http', 'C1.5': 'a_plain_http_login_gets_the_standard_session', 'C1.6': 'a_loopback_login_keeps_keep_me_signed_in'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.7': 'a plain http login sends no remember', 'C1.8': 'a loopback login still sends remember'}, timeout=5400)
grep("C1.1", 'Plain-http warning line', 'docs/DESIGN-SYSTEM.md', want=True)
grep("C1.9", r'^kind: ', 'changelog.d/1126.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C1.9', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
