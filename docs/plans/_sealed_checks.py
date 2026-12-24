"""The stage check shared by every verify script of the sealed-secrets-1519 program.

A stage runs the narrow gates below once, then the whole suite of each crate it changed. The slow
gates (`gate --fast`, the workspace suite, the doctests) run once per phase, in its end-to-end step.
"""
import os
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
LINUX = "x86_64-unknown-linux-gnu"
MAC = "x86_64-apple-darwin"


def _touched(patterns: list) -> list:
    """The files of the last commits that match a folder or a glob of the stage's list."""
    out = os.popen("git log -50 --name-only --format=").read().split()
    return sorted(
        {f for f in out for p in patterns if (p.endswith("/") and f.startswith(p)) or Path(f).match(p)}
    )


def _grep(check: str, pattern: str, globs: list, *, want: bool) -> None:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for g in globs:
        for f in sorted(TREE.glob(g)):
            if f.is_file() and rx.search(f.read_text(encoding="utf-8", errors="replace")):
                hits.append(f.relative_to(TREE).as_posix())
    ok = bool(hits) == want
    V._record(f"proof ran: {check}", ok, "" if ok else f"/{pattern}/ in {globs}: {hits[:5] or 'no match'}")


def _only(expect: dict) -> str:
    """At the phase end (`verify-all`) the whole suite ran on the same commit: only the proofs."""
    if os.environ.get("STAGED_PLAN_PROOFS_ONLY") != "1" or not expect:
        return ""
    return ' -E "' + " + ".join(f"test({name})" for name in expect.values()) + '"'


def _linux_clippy(crates: str) -> None:
    V.run_gate(
        f"cargo-zigbuild clippy --target {LINUX} --target-dir target/linux-clippy --locked {crates} "
        "--all-targets -- -D warnings",
        timeout=3600,
    )


def _mac_clippy(crates: str) -> None:
    """Compile for macOS. `main` has four macOS warnings (2026-12-24), so only a warning in the
    code of this program fails the stage."""
    ok = V.run_gate(
        f"cargo-zigbuild clippy --target {MAC} --target-dir target/mac-clippy --locked {crates} "
        "-- --cap-lints warn",
        timeout=3600,
    )
    log = V.checks[-1].log_path
    if ok and log:
        text = log.read_text(encoding="utf-8", errors="replace")
        ours = re.findall(r"--> (\S*(?:sealed|uninstall)\S*)", text)
        V._record("macOS clippy: no warning in the sealing code", not ours, ", ".join(ours[:5]))


def _cargo_lane(crates: str, platforms: tuple) -> None:
    """Cargo holds one lock per target folder, so these run one after the other."""
    V.run_gate(f"cargo clippy {crates} --locked --all-targets --all-features -- -D warnings", timeout=3600)
    V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=900)
    V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=900)
    V.run_gate("python docs/lint/gate.py added --base main", timeout=1800)
    V.run_gate("cargo nextest run -p xtask --locked", timeout=1800)
    if LINUX in platforms:
        _linux_clippy(crates)
    if MAC in platforms:
        _mac_clippy(crates)


def _light_lane(with_ui: bool) -> None:
    """Checks that use no cargo target folder; they run beside the cargo lane."""
    V.run_gate("cargo fmt --all --check")
    V.run_gate("typos")
    if with_ui:
        ui = "crates/ralphy-daemon/assets/ui"
        V.run_gate(f"npx -y -p typescript@7.0.2 tsc --noEmit -p {ui}", timeout=900)
        V.run_gate(f"npx -y oxlint@1.97.0 --deny-warnings {ui} crates/ralphy-daemon/ui-tests", timeout=900)
        V.run_gate(f"npx -y oxfmt@0.82.0 --check {ui}/*.ts", timeout=900)


def run(
    *,
    subject: str,
    report: str,
    files: list,
    proofs: dict,
    greps: tuple = (),
    ui: dict | None = None,
    platforms: tuple = (),
) -> int:
    """Check one stage. `proofs` maps a crate to its {check id: test name}; `greps` are
    (check id, pattern, globs, wanted); `ui` holds the checks a UI test settles."""
    os.chdir(TREE)
    os.environ.pop("CARGO_TARGET_DIR", None)
    os.environ.setdefault("CARGO_BUILD_JOBS", "4")
    rx = "^" + re.escape(subject)
    crates = " ".join(f"-p {c}" for c in proofs)
    V.assert_clean_tree()
    V.assert_commit_present(rx, depth=80)
    exact = [f for f in files if not f.endswith("/") and "*" not in f]
    loose = [f for f in files if f not in exact]
    V.assert_only_files_touched(exact + _touched(loose) + [report], subject=rx)
    with ThreadPoolExecutor(max_workers=2) as lanes:
        for lane in [
            lanes.submit(_cargo_lane, crates, platforms),
            lanes.submit(_light_lane, ui is not None),
        ]:
            lane.result()
    # The suites run alone: some of their tests fail under load.
    for crate, expect in proofs.items():
        V.run_proofs(
            f"cargo nextest run -p {crate} --locked --retries 2{_only(expect)}", expect=expect, timeout=3600
        )
    if ui is not None:
        V.run_proofs(
            "node --test --test-reporter=spec crates/ralphy-daemon/ui-tests", expect=ui, timeout=1800
        )
    for check, pattern, globs, want in greps:
        _grep(check, pattern, globs, want=want)
    V.assert_report_exists(report)
    return V.summarize()
