#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ session\\ and\\ device\\ cookies\\ carry\\ the\\ daemon\\ id'
REPORT = 'docs/plans/shared-host-1123-b-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/auth.rs',
    'crates/ralphy-daemon/src/auth/boot.rs',
    'crates/ralphy-daemon/src/cookie.rs',
    'crates/ralphy-daemon/src/cookie/tests.rs',
    'crates/ralphy-daemon/src/device.rs',
    'crates/ralphy-daemon/src/auth/session.rs',
    'crates/ralphy-daemon/src/routes/guard.rs',
    'crates/ralphy-daemon/src/routes/api_security/session.rs',
    'crates/ralphy-daemon/src/routes/audit_layer.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/tests/cookie_names.rs',
    'tests/browser/console/wb_console_audit.py',
    'tests/browser/security/wb_device_audit.py',
    'changelog.d/1125.md',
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
V.assert_commit_present('^refactor\\(daemon\\): move the boot of the auth state into its own module')
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_login_sets_the_session_cookie_named_for_the_daemon', 'C1.2': 'the_device_cookie_is_named_for_the_daemon', 'C1.3': 'two_daemons_keep_their_own_logins', 'C1.4': 'a_cookie_of_one_daemon_does_not_authorize_the_other', 'C1.5': 'the_old_session_cookie_name_is_ignored', 'C1.6': 'logout_clears_the_cookie_named_for_the_daemon', 'C1.7': 'a_daemon_without_identity_keeps_the_bare_names'}, timeout=5400)
grep("C1.8", 'ralphy_session|ralphy_device', 'crates/ralphy-daemon/assets/ui', want=False)
grep("C1.9", r'^kind: ', 'changelog.d/1125.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C1.9', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
