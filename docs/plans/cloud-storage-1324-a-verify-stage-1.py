#!/usr/bin/env python3
"""Stage 1 of cloud-storage-1324-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cloud\\-storage\\):\\ the\\ cloud\\ storage\\ port\\ and\\ its\\ in\\-memory\\ adapter'
REPORT = 'docs/plans/cloud-storage-1324-a-stage-1-report.md'
FILES = [
    'Cargo.toml',
    'Cargo.lock',
    'crates/xtask/tests/crate_dependencies.rs',
]
GLOBS = ['crates/ralphy-cloud-storage/*', 'crates/ralphy-cloud-storage/*/*', 'crates/ralphy-cloud-storage/*/*/*', 'crates/ralphy-cloud-storage/*/*/*/*']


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
V.run_proofs("cargo nextest run -p ralphy-cloud-storage --locked -E 'test(the_contract_holds_for_the_in_memory_adapter)|test(a_name_outside_the_allowed_segments_is_refused)|test(create_never_overwrites)|test(a_version_key_has_the_time_the_host_and_a_random_part)'", expect={'C1.1': 'the_contract_holds_for_the_in_memory_adapter', 'C1.2': 'a_name_outside_the_allowed_segments_is_refused', 'C1.3': 'create_never_overwrites', 'C1.4': 'a_version_key_has_the_time_the_host_and_a_random_part'}, timeout=5400)
V.run_proofs("cargo nextest run -p xtask --locked -E 'test(each_forbidden_edge_is_reported)|test(core_and_adapters_keep_their_dependency_edges)|test(only_the_storage_adapter_names_a_google_url)'", expect={'C1.6': 'each_forbidden_edge_is_reported', 'C1.7': 'core_and_adapters_keep_their_dependency_edges', 'C1.8': 'only_the_storage_adapter_names_a_google_url'}, timeout=5400)
grep('C1.5', 'fn (overwrite|update|replace|put)\\b', ['crates/ralphy-cloud-storage/src/lib.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
