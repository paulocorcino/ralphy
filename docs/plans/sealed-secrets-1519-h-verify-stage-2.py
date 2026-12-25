#!/usr/bin/env python3
"""Stage 2 of sealed-secrets-1519-h. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _sealed_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-daemon/src/peer/",
    "crates/ralphy-daemon/src/peer.rs",
    "crates/ralphy-daemon/src/dispatch/",
    "crates/ralphy-daemon/src/serve/",
    "crates/ralphy-cli/src/host/",
    "crates/ralphy-cli/src/host.rs",
    "docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md",
    "crates/ralphy-cli/src/doctor/sealing.rs",
    "crates/ralphy-cli/src/doctor/",
    "crates/ralphy-cli/src/cli/examples/machine.rs",
    "llms.txt",
    "docs/ARCHITECTURE.md",
    "changelog.d/1527.md",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.1": "a_tunnel_that_opens_retries_its_host",
        "C2.3": "one_key_replacement_runs_at_a_time",
        "C2.6": "the_first_sealing_asks_for_a_new_key",
    },
    "ralphy-cli": {
        "C2.2": "doctor_names_the_hosts_with_an_old_key",
        "C2.4": "a_cut_write_keeps_the_keys_file",
        "C2.5": "the_new_line_keeps_the_options",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): run the peer key replacement in the background (#1527)",
        report="docs/plans/sealed-secrets-1519-h-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
