#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ send\\ each\\ vault\\ after\\ it\\ changes,\\ when\\ the\\ vault\\ space\\ is\\ on'
REPORT = 'docs/plans/cloud-storage-1324-c-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/schedule.rs',
    'crates/ralphy-daemon/src/vault/cloud/tests.rs',
    'crates/ralphy-daemon/src/vault/capture/vault_file.rs',
    'crates/ralphy-daemon/src/vault/capture.rs',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/src/attention.rs',
    'crates/ralphy-daemon/src/attention/cloud.rs',
    'crates/ralphy-daemon/src/routes/api_cloud_storage.rs',
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/verb/class.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/access.rs',
    'crates/ralphy-daemon/src/wording.rs',
    'crates/ralphy-daemon/assets/wording/daemon.json',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(no_vault_is_sent_while_the_space_is_off)|test(captures_within_the_delay_send_once)|test(an_excluded_vault_is_never_sent)|test(a_failed_send_raises_a_request_until_a_good_send)|test(a_full_quota_raises_its_own_request)|test(the_space_switch_takes_only_a_bool)|test(a_bearer_cannot_exclude_a_vault)'", expect={'C1.1': 'no_vault_is_sent_while_the_space_is_off', 'C1.2': 'captures_within_the_delay_send_once', 'C1.3': 'an_excluded_vault_is_never_sent', 'C1.4': 'a_failed_send_raises_a_request_until_a_good_send', 'C1.5': 'a_full_quota_raises_its_own_request', 'C1.6': 'the_space_switch_takes_only_a_bool', 'C1.7': 'a_bearer_cannot_exclude_a_vault'}, timeout=5400)
grep('C1.8', 'SEND_DELAY: Duration = Duration::from_secs\\(60\\)', ['crates/ralphy-daemon/src/vault/cloud/schedule.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
