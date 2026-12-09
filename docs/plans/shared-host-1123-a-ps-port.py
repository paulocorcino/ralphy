#!/usr/bin/env python3
"""Proof helper of shared-host-1123-a Stage 4: call `Get-DaemonPort` of scripts/update-ralphy.ps1 alone.

`python docs/plans/shared-host-1123-a-ps-port.py recorded|stored|default` loads only that function from the
script's syntax tree (nothing else of the script runs), calls it on a temp store, and prints
`ps-port <case> ok` when it returns the expected port. Run it from the tree's root.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

TREE = Path(__file__).resolve().parents[2]
SCRIPT = TREE / "scripts" / "update-ralphy.ps1"
CASES = {
    "recorded": (["daemon", "--port", "7300"], None, 7300),
    "stored": (["daemon"], "id = \"01J0000000000000000000000A\"\nport = 7261\n", 7261),
    "default": (["daemon"], None, 7257),
}


def main(case: str) -> int:
    argv, toml, want = CASES[case]
    with tempfile.TemporaryDirectory() as store:
        if toml is not None:
            Path(store, "daemon.toml").write_text(toml, encoding="utf-8")
        args = ",".join(f"'{a}'" for a in argv)
        ps = (
            "$ErrorActionPreference = 'Stop'; "
            "$ast = [System.Management.Automation.Language.Parser]::ParseFile("
            f"'{SCRIPT}', [ref]$null, [ref]$null); "
            "$f = $ast.FindAll({ param($n) $n -is "
            "[System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-DaemonPort' }, "
            "$true) | Select-Object -First 1; "
            "if (-not $f) { Write-Output 'no Get-DaemonPort'; exit 3 }; "
            ". ([scriptblock]::Create($f.Extent.Text)); "
            f"Get-DaemonPort -Argv @({args}) -StoreDir '{store}'"
        )
        out = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", ps],
                             capture_output=True, text=True, encoding="utf-8", errors="replace")
    got = out.stdout.strip().splitlines()[-1:] or [""]
    print(out.stdout, out.stderr, sep="\n")
    if out.returncode == 0 and got[0].strip() == str(want):
        print(f"ps-port {case} ok")
        return 0
    print(f"ps-port {case} FAILED: want {want}, got {got[0]!r} (exit {out.returncode})")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
