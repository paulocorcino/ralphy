#!/usr/bin/env python3
"""Stage 1 of resources-1449-i: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^build\\(machine\\):\\ the\\ GPU\\ crates\\ pass\\ cargo\\ deny\\ \\(\\#1458\\)'
REPORT = 'docs/plans/resources-1449-i-stage-1-report.md'
FILES = ['crates/ralphy-machine/Cargo.toml', 'Cargo.lock', 'crates/ralphy-machine/src/gpu.rs', 'crates/ralphy-machine/src/gpu/windows.rs', 'crates/ralphy-machine/src/gpu/linux.rs', 'crates/ralphy-machine/src/gpu/macos.rs', 'crates/ralphy-machine/src/gpu/tests.rs', 'crates/ralphy-machine/src/lib.rs']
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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target' / 'mac-clippy')
V.run_gate('cargo clippy --target x86_64-apple-darwin -p ralphy-machine --locked --all-targets -- -D warnings', timeout=3600)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
V.run_proofs('cargo deny --all-features check bans && echo PASS gpu_crates_pass_bans', expect={'C1.1': 'gpu_crates_pass_bans'}, timeout=5400)
V.run_proofs('cargo deny --all-features check licenses && echo PASS gpu_crates_pass_licenses', expect={'C1.2': 'gpu_crates_pass_licenses'}, timeout=5400)
V.run_proofs('cargo tree --locked -i objc2 --target x86_64-apple-darwin && echo PASS one_objc2_version', expect={'C1.3': 'one_objc2_version'}, timeout=5400)
V.run_proofs("cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(/^gpu::/)'", expect={'C1.4': 'recorded_pdh_values_give_each_adapter'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
