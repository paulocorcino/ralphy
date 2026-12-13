#!/usr/bin/env python3
"""Stage 3 of cloud-storage-1324-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ send\\ a\\ vault\\ to\\ cloud\\ storage\\ on\\ request'
REPORT = 'docs/plans/cloud-storage-1324-a-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/dispatch/verb/class.rs',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/src/serve/listen.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/shared.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/Cargo.toml',
    'Cargo.lock',
    'crates/ralphy-daemon/src/vault.rs',
    'crates/ralphy-daemon/src/vault/cloud.rs',
    'crates/ralphy-daemon/src/vault/cloud/tests.rs',
    'crates/ralphy-daemon/src/vault/verbs.rs',
    'crates/ralphy-daemon/src/vault/access.rs',
    'crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs',
    'crates/ralphy-daemon/src/routes/ws_command.rs',
    'crates/ralphy-daemon/tests/boot_secrets.rs',
    'crates/ralphy-daemon/tests/serve_pidfile.rs',
    'crates/ralphy-cli/src/daemon.rs',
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
V.run_proofs("cargo nextest run -p ralphy-daemon --locked -E 'test(send_now_creates_a_version_and_meta_json)|test(a_second_send_adds_a_version_and_keeps_one_meta_json)|test(the_vault_state_shows_the_send)|test(a_failed_send_is_shown_as_failed)|test(a_bearer_cannot_send_a_vault)|test(without_a_provider_the_cloud_is_not_available)'", expect={'C3.1': 'send_now_creates_a_version_and_meta_json', 'C3.2': 'a_second_send_adds_a_version_and_keeps_one_meta_json', 'C3.3': 'the_vault_state_shows_the_send', 'C3.4': 'a_failed_send_is_shown_as_failed', 'C3.5': 'a_bearer_cannot_send_a_vault', 'C3.6': 'without_a_provider_the_cloud_is_not_available'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
