#!/usr/bin/env python3
"""Stage 3 of containers-1426-c. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "crates/ralphy-containers/",
    "crates/ralphy-daemon/src/dispatch/engine.rs",
    "crates/ralphy-daemon/src/dispatch/verb.rs",
    "crates/ralphy-daemon/src/dispatch/verb/all.rs",
    "crates/ralphy-daemon/src/dispatch/verb/class.rs",
    "crates/ralphy-daemon/src/dispatch/argv.rs",
    "crates/ralphy-daemon/src/dispatch/tests/",
    "crates/ralphy-daemon/src/routes/ws_command.rs",
    "crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs",
    "crates/ralphy-daemon/src/routes/ws_command/oneshot.rs",
    "crates/ralphy-daemon/src/routes/audit_layer/",
    "crates/ralphy-daemon/src/routes/audit_layer.rs",
    "crates/ralphy-daemon/src/audit/event.rs",
    "crates/ralphy-daemon/src/wording.rs",
    "assets/wording/daemon.json",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/ui-tests/",
    "crates/ralphy-daemon/assets/ui/wb-containers-actions.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.ts",
    "crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html",
    "crates/ralphy-daemon/assets/ui/globals.d.ts",
    "crates/ralphy-daemon/assets/ui/wb-fail.ts",
    "crates/xtask/tests/ui_contract/reply_fields.rs",
    "crates/xtask/tests/ratchets/peer_reply_pin.rs",
    "docs/ARCHITECTURE.md",
]
PROOFS = {
    "ralphy-containers": {
        "C3.5": "start_stop_and_restart_reach_the_engine",
    },
    "ralphy-daemon": {
        "C3.1": "every_engine_verb_is_under_the_engine_name_space",
        "C3.2": "a_malformed_target_never_reaches_the_engine",
        "C3.3": "a_bearer_is_refused_every_engine_verb",
        "C3.4": "an_engine_operation_writes_one_audit_line",
    },
    "xtask": {},
}
UI = {
    "C3.6": "an operation shows its progress and its error",
}

sys.exit(
    checks.run(
        subject="feat(daemon): start, stop and restart a container (#1434)",
        report="docs/plans/containers-1426-c-stage-3-report.md",
        files=FILES,
        proofs=PROOFS,
        ui=UI,
    )
)
