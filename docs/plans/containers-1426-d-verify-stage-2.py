#!/usr/bin/env python3
"""Stage 2 of containers-1426-d. Run it from the root of the tree, after the commit."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _containers_checks as checks  # noqa: E402

FILES = [
    "docs/adr/0105-the-ade-shows-the-containers-of-each-host.md",
    "crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs",
    "crates/ralphy-daemon/src/routes/ws_command.rs",
    "crates/ralphy-daemon/src/routes/api_peer.rs",
    "crates/ralphy-daemon/src/routes/audit_layer.rs",
    "crates/ralphy-daemon/src/routes/audit_layer/",
    "crates/ralphy-daemon/src/audit/event.rs",
    "crates/ralphy-daemon/src/mux/kinds/containers/",
    "crates/ralphy-daemon/src/peer/client/",
    "crates/ralphy-daemon/src/routes/ws_session/relay.rs",
    "crates/ralphy-daemon/src/routes/ws_session/peer_console.rs",
    "crates/ralphy-daemon/tests/containers/",
    "crates/ralphy-daemon/src/tests/peer_session_query.rs",
]
PROOFS = {
    "ralphy-daemon": {
        "C2.1": "a_relayed_operation_is_audited_once_on_the_peer",
        "C2.2": "a_peer_serves_an_engine_verb_and_routes_it_nowhere",
        "C2.3": "a_log_follow_of_a_peer_loses_no_line",
        "C2.4": "closing_the_page_ends_the_follow_on_the_peer",
        "C2.5": "a_relay_that_times_out_is_sent_once",
        "C2.6": "a_container_shell_on_a_wsl_peer_is_relayed",
        "C2.7": "the_words_of_a_peers_engine_reach_no_bearer",
    },
}

sys.exit(
    checks.run(
        subject="feat(daemon): operate the containers of a peer (#1436)",
        report="docs/plans/containers-1426-d-stage-2-report.md",
        files=FILES,
        proofs=PROOFS,
    )
)
