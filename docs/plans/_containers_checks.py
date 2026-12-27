"""The checks shared by every verify script of the containers-1426 program.

A stage runs the narrow gates below once, then the suite of each crate it changed. The slow gates run once per phase:
`python -B docs/plans/_containers_checks.py final`. `verify-all` then reads the proofs from the logs of that run, so no
test runs twice on the same code. `baseline` is what Stage 0 runs.
"""
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _sealed_checks import _grep, _linux_clippy, _touched  # noqa: E402
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
LOGS = TREE / "docs" / "plans" / "logs"
UI = "crates/ralphy-daemon/assets/ui"
UI_TESTS = "crates/ralphy-daemon/ui-tests"
DAEMON = "ralphy-daemon"

GATE = "cargo run -q -p xtask -- gate --fast"
FINAL = {
    "gate": GATE,
    "suite": "cargo nextest run --workspace --locked --retries 2 --no-fail-fast",
    "doctest": "cargo test --doc --workspace --locked",
}


def _env() -> None:
    os.chdir(TREE)
    os.environ.pop("CARGO_TARGET_DIR", None)
    os.environ.setdefault("CARGO_BUILD_JOBS", "4")


def _git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=TREE, capture_output=True, text=True, check=False).stdout.strip()


# ------------------------------------------------------------------ one stage


def _cargo_lane(crates: list, linux: bool) -> None:
    """Cargo holds one lock per target folder, so these run one after the other."""
    if crates:
        names = " ".join(f"-p {c}" for c in crates)
        V.run_gate(f"cargo clippy {names} --locked --all-targets --all-features -- -D warnings", timeout=3600)
        V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=900)
        os.environ["RUSTDOCFLAGS"] = "-D warnings"
        V.run_gate(f"cargo doc {names} --no-deps --locked", timeout=1800)
        if linux:
            _linux_clippy(names)
    V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=900)
    V.run_gate("cargo run -q -p xtask -- ui-copy --check", timeout=900)
    V.run_gate("python docs/lint/gate.py added --base main", timeout=1800)


def _light_lane(ui: bool) -> None:
    """Checks that use no cargo target folder; they run beside the cargo lane."""
    V.run_gate("cargo fmt --all --check")
    V.run_gate("typos")
    V.run_gate("taplo fmt --check")
    V.run_gate("npx -y markdownlint-cli2@0.24.2", timeout=900)
    V.run_gate("npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates", timeout=900)
    if ui:
        V.run_gate(f"npx -y -p typescript@7.0.2 tsc --noEmit -p {UI}", timeout=900)
        V.run_gate(f"npx -y oxlint@1.97.0 --deny-warnings {UI} {UI_TESTS}", timeout=900)
        V.run_gate(f"npx -y oxfmt@0.82.0 --check {UI}/*.ts", timeout=900)
        V.run_gate(f"npx -y stylelint@18.2.0 {UI}/styles/*.css", timeout=900)
        V.run_gate(f"npx -y html-validate@11.27.0 {UI}", timeout=900)


def _suites(proofs: dict, ui: dict | None) -> None:
    """The suites run alone: some of their tests fail under load."""
    for crate, expect in {"xtask": {}, **proofs}.items():
        V.run_proofs(f"cargo nextest run -p {crate} --locked --retries 2", expect=expect, timeout=3600)
    if ui is None:
        return
    if DAEMON not in proofs:
        V.run_gate(f'cargo nextest run --locked -p {DAEMON} --lib -E "test(/^tests::/)"', timeout=3600)
    V.run_proofs(f"node --test --test-reporter=spec {UI_TESTS}", expect=ui, timeout=1800)


def run(
    *,
    subject: str,
    report: str,
    files: list,
    proofs: dict | None = None,
    ui: dict | None = None,
    greps: tuple = (),
    linux: bool = False,
) -> int:
    """Check one stage. `proofs` maps each changed crate to its {check id: test name}; `ui` holds the checks a UI test
    settles, and `None` says that the ADE did not change; `greps` are (check id, pattern, globs, wanted)."""
    _env()
    proofs = proofs or {}
    if os.environ.get("STAGED_PLAN_PROOFS_ONLY") == "1":
        _from_final_logs(proofs, ui or {})
    else:
        rx = "^" + re.escape(subject)
        V.assert_clean_tree()
        V.assert_commit_present(rx, depth=80)
        exact = [f for f in files if not f.endswith("/") and "*" not in f]
        loose = [f for f in files if f not in exact]
        V.assert_only_files_touched(exact + _touched(loose) + [report], subject=rx)
        with ThreadPoolExecutor(max_workers=2) as lanes:
            for lane in [lanes.submit(_cargo_lane, list(proofs), linux), lanes.submit(_light_lane, ui is not None)]:
                lane.result()
        _suites(proofs, ui)
        V.assert_report_exists(report)
    for check, pattern, globs, want in greps:
        _grep(check, pattern, globs, want=want)
    return V.summarize()


# ------------------------------------------------------------------ one phase


def _log(name: str) -> Path:
    return LOGS / f"containers-1426-final-{name}.log"


def _proven(name: str) -> bool:
    """Whether the green final log `name` ran on the code of `HEAD`: later commits changed only docs/plans."""
    log = _log(name)
    if not log.is_file():
        return False
    text = log.read_text(encoding="utf-8", errors="replace")
    commit = re.search(r"^commit: (\S+)", text)
    if not commit or not text.rstrip().endswith("exit: 0"):
        return False
    diff = subprocess.run(
        ["git", "diff", "--quiet", commit.group(1), "HEAD", "--", ".", ":(exclude)docs/plans"], cwd=TREE, check=False
    )
    return diff.returncode == 0


def _names_passed(log: Path) -> set:
    """The tests a runner's log reports as passed: nextest `PASS`, TAP `ok`."""
    text = log.read_text(encoding="utf-8", errors="replace")
    rust = re.findall(r"^\s*(?:TRY \d+ )?PASS \[[^\]]*\].*?(\S+)\s*$", text, re.MULTILINE)
    tap = re.findall(r"^\s*ok \d+ - (.+?)(?: # .*)?$", text, re.MULTILINE)
    return {n.rsplit("::", 1)[-1] for n in rust} | {n.replace("\\#", "#") for n in tap}


def _from_final_logs(proofs: dict, ui: dict) -> None:
    rust = {check: name for expect in proofs.values() for check, name in expect.items()}
    for kind, wanted in (("suite", rust), ("ui", ui)):
        if not wanted:
            continue
        fresh = _proven("suite" if kind == "suite" else "gate")
        V._record(f"the final {kind} log is green on this code", fresh, "" if fresh else "run `final` first")
        passed = _names_passed(_log(kind)) if fresh else set()
        for check, name in wanted.items():
            V._record(f"proof ran: {check}", name in passed, "" if name in passed else f"not in the log: {name}")


def _run_logged(name: str, command: str) -> int:
    LOGS.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    with _log(name).open("w", encoding="utf-8", newline="\n") as out:
        out.write(f"commit: {_git('rev-parse', 'HEAD')}\n$ {command}\n")
        out.flush()
        code = subprocess.run(command, shell=True, cwd=TREE, stdout=out, stderr=subprocess.STDOUT, check=False).returncode
        out.write(f"\nexit: {code}\n")
    print(f"[{'PASS' if code == 0 else 'FAIL'}] {name}: {command} ({time.monotonic() - started:.0f} s)")
    return code


def _keep_ui_log() -> None:
    """The gate overwrites its step logs; the UI proofs are read from this copy."""
    step = TREE / "target" / "gate" / "ui-tests.log"
    if step.is_file():
        _log("ui").write_text(step.read_text(encoding="utf-8", errors="replace"), encoding="utf-8", newline="\n")


def final() -> int:
    """The Final gates of a phase. A gate that is green on this code already is not run again."""
    if _git("status", "--porcelain"):
        print("[FAIL] the tree is dirty: commit first")
        return 1
    failed = 0
    for name, command in FINAL.items():
        if _proven(name):
            print(f"[PASS] {name}: green on this code already")
            continue
        code = _run_logged(name, command)
        if name == "gate":
            _keep_ui_log()
        failed += code != 0
    return 1 if failed else 0


def baseline() -> int:
    """Stage 0: the Final gates of the phase before prove the start; the first phase runs `gate --fast`."""
    if all(_proven(name) for name in FINAL):
        print("[PASS] baseline: the Final gates are green on this code")
        return 0
    code = _run_logged("gate", GATE)
    _keep_ui_log()
    return code


if __name__ == "__main__":
    _env()
    commands = {"final": final, "baseline": baseline}
    chosen = commands.get(sys.argv[1] if len(sys.argv) > 1 else "")
    if chosen is None:
        sys.exit("usage: _containers_checks.py final | baseline")
    sys.exit(chosen())
