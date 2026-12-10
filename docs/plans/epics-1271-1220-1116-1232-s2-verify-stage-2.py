#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-s2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ setup\\ routes\\ trade\\ the\\ setup\\ code\\ for\\ a\\ setup\\ cookie'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s2-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/audit.rs',
    'crates/ralphy-daemon/src/routes/audit_layer.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/api_setup.rs',
    'crates/ralphy-daemon/src/routes/api_setup/cookie.rs',
    'crates/ralphy-daemon/tests/setup_routes.rs',
]
GLOBS = [
    'crates/ralphy-daemon/src/audit/event*.rs',
]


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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'a_setup_route_without_the_setup_cookie_is_refused_on_every_policy', 'C2.2': 'a_wrong_setup_code_is_refused', 'C2.3': 'repeated_wrong_setup_codes_are_throttled', 'C2.4': 'the_setup_code_in_a_query_string_is_ignored', 'C2.5': 'a_right_setup_code_sets_the_setup_cookie', 'C2.6': 'a_rename_through_the_setup_changes_the_identity', 'C2.7': 'an_invalid_name_is_refused_with_its_reason', 'C2.8': 'the_setup_start_and_end_are_in_the_audit_log', 'C2.9': 'the_setup_routes_answer_conflict_after_the_setup_is_done', 'C2.11': 'the_setup_routes_never_log_the_code'}, timeout=5400)
grep('C2.10', 'Query<|Path<', ['crates/ralphy-daemon/src/routes/api_setup*'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
