"""Throwaway: run Windows OpenSSH against the test sshd in the shapes the daemon could use."""
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SSH = r"C:\Windows\System32\OpenSSH\ssh.exe"
LOG = HERE / "askpass.log"
NO_WINDOW = 0x08000000
DETACHED = 0x00000008


def base(key, batch):
    return [
        SSH, "-F", str(HERE / "empty_config"), "-p", "2299",
        "-o", f"BatchMode={batch}",
        "-o", "StrictHostKeyChecking=yes",
        "-o", f"UserKnownHostsFile={HERE / 'known_hosts'}",
        "-o", "PreferredAuthentications=publickey",
        "-o", "NumberOfPasswordPrompts=1",
        "-o", "ConnectTimeout=10",
        "-o", "IdentitiesOnly=yes",
        "-o", "IdentityAgent=none",
        "-i", str(HERE / key),
        "user@127.0.0.1", "echo connected",
    ]


def run(name, argv, askpass=None, require=None, flags=0, env_extra=None):
    LOG.unlink(missing_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("SSH_")}
    env.pop("DISPLAY", None)
    if askpass:
        env["SSH_ASKPASS"] = str(HERE / askpass)
    if require:
        env["SSH_ASKPASS_REQUIRE"] = require
    env.update(env_extra or {})
    try:
        p = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True, text=True,
                           env=env, creationflags=flags, timeout=40)
        out = (p.stdout + p.stderr).strip().replace("\n", " | ")
        rc = p.returncode
    except subprocess.TimeoutExpired:
        out, rc = "TIMEOUT (40 s)", "-"
    calls = LOG.read_text().strip().replace("\n", " | ") if LOG.exists() else "not called"
    print(f"{name}\n  rc={rc} out={out[:300]}\n  askpass: {calls}")


cases = sys.argv[1:] or ["all"]
want = lambda c: "all" in cases or c in cases  # noqa: E731
if want("W1"):
    run("W1 plain key, BatchMode=yes", base("plain_key", "yes"))
if want("W2"):
    run("W2 encrypted key, BatchMode=yes, askpass.exe + force", base("enc_key", "yes"),
        "askpass.exe", "force")
if want("W3"):
    run("W3 encrypted key, BatchMode=no, askpass.exe + force", base("enc_key", "no"),
        "askpass.exe", "force")
if want("W4"):
    run("W4 encrypted key, BatchMode=no, askpass.bat + force", base("enc_key", "no"),
        "askpass.bat", "force")
if want("W5"):
    run("W5 = W3 with CREATE_NO_WINDOW", base("enc_key", "no"), "askpass.exe", "force",
        NO_WINDOW)
if want("W6"):
    run("W6 = W3 with DETACHED_PROCESS (no console)", base("enc_key", "no"), "askpass.exe",
        "force", DETACHED)
if want("W7"):
    (HERE / "passphrase").write_text("wrong-pass")
    run("W7 = W3, wrong passphrase", base("enc_key", "no"), "askpass.exe", "force")
    (HERE / "passphrase").write_text("spike-pass-1")
if want("W8"):
    run("W8 encrypted key, BatchMode=no, askpass.exe, no REQUIRE", base("enc_key", "no"),
        "askpass.exe", None, DETACHED)
if want("W9"):
    run("W9 encrypted key, BatchMode=no, no askpass, no console", base("enc_key", "no"),
        None, None, DETACHED)
