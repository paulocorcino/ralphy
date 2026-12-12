#!/usr/bin/env python3
"""Record one real Claude plan quota reply (ADR-0098 D11), or check a recorded one.

Usage:
  python record-claude.py            run `claude` once and save the raw reply (gitignored)
  python record-claude.py --check F  print `PASS no turn, token or cost` or exit 1
"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
RAW = HERE / 'logs' / 'q3-claude-usage-raw.json'
# The D11 argument list, as a list: never a string, never through a shell.
D11_ARGS = [
    '-p', '/usage', '--safe-mode', '--model', 'haiku', '--tools', '', '--strict-mcp-config',
    '--max-turns', '1', '--max-budget-usd', '0.01', '--no-session-persistence',
    '--output-format', 'json',
]
TIMEOUT_S = 60


def problems(reply: dict) -> list:
    found = []
    if reply.get('local_command') != 'usage':
        found.append('not marked local_command: "usage"')
    if (reply.get('num_turns') or 0) > 0:
        found.append('reports a turn')
    usage = reply.get('usage') or {}
    for key, value in usage.items():
        if isinstance(value, (int, float)) and 'token' in key and value > 0:
            found.append(f'reports tokens ({key})')
    for model in (reply.get('modelUsage') or {}).values():
        if any(isinstance(v, (int, float)) and v > 0 for v in model.values()):
            found.append('reports model use')
    if (reply.get('total_cost_usd') or 0) > 0:
        found.append('reports a cost')
    return found


def check(path: Path) -> int:
    try:
        reply = json.loads(path.read_text(encoding='utf-8'))
    except (OSError, ValueError) as err:
        print(f'FAIL cannot read {path}: {err}')
        return 1
    found = problems(reply)
    if found:
        print('FAIL ' + '; '.join(found))
        return 1
    print('PASS no turn, token or cost')
    return 0


def snapshot(home: Path) -> dict:
    state = {}
    targets = [home / '.claude.json']
    root = home / '.claude'
    if root.is_dir():
        targets += [p for p in root.rglob('*') if p.is_file()]
    for p in targets:
        try:
            st = p.stat()
        except OSError:
            continue
        state[str(p.relative_to(home)).replace('\\', '/')] = (st.st_size, st.st_mtime_ns)
    return state


def record() -> int:
    if RAW.exists():
        print(f'REFUSED: {RAW.name} exists; the read runs only once')
        return 1
    exe = shutil.which('claude')
    if exe is None:
        print('STOP: claude is not on PATH')
        return 2
    print('argument list:', json.dumps(['claude'] + D11_ARGS))
    home = Path.home()
    before = snapshot(home)
    with tempfile.TemporaryDirectory(prefix='q3-claude-') as cwd:
        try:
            done = subprocess.run([exe] + D11_ARGS, cwd=cwd, shell=False, capture_output=True,
                                  stdin=subprocess.DEVNULL, timeout=TIMEOUT_S)
        except subprocess.TimeoutExpired:
            print('STOP: no reply in time')
            return 1
    after = snapshot(home)
    RAW.parent.mkdir(parents=True, exist_ok=True)
    RAW.write_bytes(done.stdout)
    print(f'exit {done.returncode}; raw reply saved, {len(done.stdout)} bytes')
    changed = sorted(k for k in set(before) | set(after) if before.get(k) != after.get(k))
    print('changed files under the home folder (names only):')
    for name in changed:
        print('  ' + name)
    return check(RAW)


def main() -> int:
    if len(sys.argv) == 3 and sys.argv[1] == '--check':
        return check(Path(sys.argv[2]))
    if len(sys.argv) == 1:
        return record()
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main())
