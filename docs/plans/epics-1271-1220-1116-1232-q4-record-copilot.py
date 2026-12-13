#!/usr/bin/env python3
"""Record one real `account.getQuota` reply of `copilot --headless --stdio`.

Sends no prompt and starts no session: only `ping` (to learn the framing) and
`account.getQuota`. No shell, cwd a new empty temp dir, 30 s limit. The raw
exchange goes to docs/plans/logs/q4-copilot-quota-raw.txt (gitignored); the
redacted reply goes to the fixture. Nothing from the reply is printed.

  python <this> [--fixture <out.json>]   record once
  python <this> --check <file>           check a fixture
"""
import ast
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

TREE = Path(__file__).resolve().parents[2]
RAW = TREE / 'docs/plans/logs/q4-copilot-quota-raw.txt'
FIXTURE = TREE / 'crates/ralphy-agent-copilot/tests/fixtures/get_quota_reply.json'
MARKER = 'quota-secret-marker'
LIMIT_S = 30.0
EMAIL = re.compile(r'[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+')
SECRET_KEY = re.compile(r'(id|login|user|email|token|account|name|org|sku|host|url)', re.I)
SESSION_KEY = re.compile(r'session', re.I)


def reader(stream, out: queue.Queue) -> None:
    while True:
        chunk = stream.read1(65536) if hasattr(stream, 'read1') else stream.read(1)
        if not chunk:
            out.put(None)
            return
        out.put(chunk)


class Wire:
    def __init__(self, proc, log):
        self.proc = proc
        self.log = log
        self.q: queue.Queue = queue.Queue()
        self.buf = b''
        self.framing = 'content-length'
        threading.Thread(target=reader, args=(proc.stdout, self.q), daemon=True).start()

    def pump(self, deadline: float) -> bool:
        try:
            chunk = self.q.get(timeout=max(0.05, deadline - time.monotonic()))
        except queue.Empty:
            return False
        if chunk is None:
            raise RuntimeError('copilot closed its stdout')
        self.log.write(f'<<< {chunk!r}\n')
        self.buf += chunk
        return True

    def send(self, msg: dict) -> None:
        body = json.dumps(msg).encode()
        if self.framing == 'content-length':
            data = b'Content-Length: %d\r\n\r\n' % len(body) + body
        else:
            data = body + b'\n'
        self.log.write(f'>>> {data!r}\n')
        self.proc.stdin.write(data)
        self.proc.stdin.flush()

    def take(self):
        """One whole message from the buffer, or None."""
        if self.buf.lstrip().startswith(b'Content-Length'):
            self.framing = 'content-length'
            head, sep, rest = self.buf.partition(b'\r\n\r\n')
            if not sep:
                return None
            size = int(re.search(rb'Content-Length:\s*(\d+)', head).group(1))
            if len(rest) < size:
                return None
            self.buf = rest[size:]
            return json.loads(rest[:size])
        line, sep, rest = self.buf.partition(b'\n')
        if not sep:
            return None
        self.framing = 'json-lines'
        self.buf = rest
        return json.loads(line) if line.strip() else self.take()

    def call(self, rid: int, method: str, params, deadline: float):
        self.send({'jsonrpc': '2.0', 'id': rid, 'method': method, 'params': params})
        while time.monotonic() < deadline:
            msg = self.take()
            while msg is not None:
                if msg.get('id') == rid and ('result' in msg or 'error' in msg):
                    return msg
                self.log.write(f'--- other message: method={msg.get("method")}\n')
                msg = self.take()
            self.pump(deadline)
        raise TimeoutError(f'no reply to {method}')


def redact(value, key: str = ''):
    if isinstance(value, dict):
        return {k: redact(v, k) for k, v in value.items()}
    if isinstance(value, list):
        return [redact(v, key) for v in value]
    if isinstance(value, str):
        if EMAIL.search(value) or (SECRET_KEY.search(key) and not key.endswith('Date')):
            return MARKER
    return value


def record(fixture: Path) -> int:
    exe = shutil.which('copilot')
    if not exe:
        print('HALT copilot is not on PATH')
        return 2
    env = {k: v for k, v in os.environ.items()
           if k not in ('COPILOT_GITHUB_TOKEN', 'GH_TOKEN', 'GITHUB_TOKEN')}
    RAW.parent.mkdir(parents=True, exist_ok=True)
    deadline = time.monotonic() + LIMIT_S
    with tempfile.TemporaryDirectory() as cwd, open(RAW, 'w', encoding='utf-8', newline='\n') as log:
        log.write(f'argv: {[exe, "--headless", "--stdio"]} cwd: empty temp dir\n')
        proc = subprocess.Popen([exe, '--headless', '--stdio'], cwd=cwd, env=env,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE)
        try:
            wire = Wire(proc, log)
            # The CLI's own first bytes, if it speaks first.
            first = time.monotonic() + 1.5
            while time.monotonic() < first and wire.pump(first):
                pass
            log.write(f'first bytes before any request: {wire.buf[:80]!r}\n')
            ping = wire.call(1, 'ping', {}, deadline)
            log.write(f'framing: {wire.framing}; ping ok: {"result" in ping}\n')
            reply = wire.call(2, 'account.getQuota', {}, deadline)
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            log.write(f'stderr: {proc.stderr.read()!r}\n')
    if 'error' in reply:
        print(f'FAIL account.getQuota answered an error (framing {wire.framing}); see the raw log')
        return 1
    write_fixture(fixture, reply)
    print(f'recorded with framing {wire.framing}; raw exchange in {RAW.relative_to(TREE)}')
    return 0


def write_fixture(fixture: Path, reply: dict) -> None:
    fixture.parent.mkdir(parents=True, exist_ok=True)
    fixture.write_text(json.dumps(redact(reply), indent=2) + '\n', encoding='utf-8', newline='\n')


def from_raw(fixture: Path) -> int:
    """Rebuild the fixture from the raw log, with no new run of the CLI."""
    data = b''.join(ast.literal_eval(line[4:])
                    for line in RAW.read_text(encoding='utf-8').splitlines()
                    if line.startswith('<<< '))
    for m in re.finditer(rb'Content-Length:\s*(\d+)\r\n\r\n', data):
        body = data[m.end():m.end() + int(m.group(1))]
        msg = json.loads(body)
        if msg.get('id') == 2 and 'result' in msg:
            write_fixture(fixture, msg)
            print('fixture rebuilt from the raw log')
            return 0
    print('FAIL no account.getQuota reply in the raw log')
    return 1


def has_session(value) -> bool:
    if isinstance(value, dict):
        return any(SESSION_KEY.search(k) or has_session(v) for k, v in value.items())
    if isinstance(value, list):
        return any(has_session(v) for v in value)
    return False


def check(path: Path) -> int:
    doc = json.loads(path.read_text(encoding='utf-8'))
    result = doc.get('result', doc)
    snapshots = result.get('quotaSnapshots') if isinstance(result, dict) else None
    entries = snapshots if isinstance(snapshots, dict) else {}
    if not entries:
        print('FAIL the reply has no quota entries')
        return 1
    if has_session(doc):
        print('FAIL the reply mentions a session')
        return 1
    if EMAIL.search(path.read_text(encoding='utf-8')):
        print('FAIL the reply holds an e-mail address')
        return 1
    print('PASS the reply has quota entries and no session')
    return 0


def main() -> int:
    args = sys.argv[1:]
    if args[:1] == ['--check'] and len(args) == 2:
        return check(Path(args[1]))
    if args[:1] == ['--fixture'] and len(args) == 2:
        return record(Path(args[1]))
    if args == ['--from-raw']:
        return from_raw(FIXTURE)
    if not args:
        return record(FIXTURE)
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main())
