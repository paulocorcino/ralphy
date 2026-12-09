#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-d: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ install\\ gives\\ a\\ shared\\ host\\ a\\ network\\ bind\\ and\\ a\\ required\\ login'
REPORT = 'docs/plans/shared-host-1123-d-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/shared_host.rs',
    'crates/ralphy-cli/src/daemon/shared_host/tests.rs',
    'crates/ralphy-cli/src/daemon/first_start/install_port.rs',
    'crates/ralphy-cli/src/daemon/first_start.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/locate.rs',
    'crates/ralphy-daemon/src/listen.rs',
    'crates/ralphy-cli/src/cli/tests/daemon_cmd.rs',
    'crates/ralphy-cli/tests/verbs/daemon_posture.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
    'changelog.d/1127.md',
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
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.1': 'person_accounts_in_passwd_counts_login_shells_from_uid_1000', 'C1.2': 'person_accounts_in_dscl_counts_uids_from_501', 'C1.3': 'person_profiles_count_only_local_user_sids', 'C1.4': 'a_host_is_shared_with_a_neighbor_or_a_second_person_account', 'C1.5': 'a_shared_install_binds_the_network_and_requires_a_login', 'C1.6': 'a_single_user_install_keeps_loopback_and_the_open_login', 'C1.7': 'a_shared_install_without_an_authenticator_does_not_start', 'C1.8': 'require_login_without_an_authenticator_refuses_to_start', 'C1.9': 'the_bind_flag_wins_over_the_stored_bind', 'C1.10': 'install_reports_port_address_and_login_in_one_line', 'C1.11': 'inside_wsl_only_person_accounts_decide'}, timeout=5400)
grep("C1.12", r'^kind: ', 'changelog.d/1127.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C1.12', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
