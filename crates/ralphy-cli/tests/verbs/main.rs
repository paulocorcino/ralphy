//! End-to-end coverage of the `ralphy` verbs: each module drives the real
//! `ralphy` binary against isolated temp repos, never the checkout under test.
//! No module sets an env var on the test process, so they share one binary.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

mod support;

#[path = "../../../ralphy-daemon/tests/support/golden.rs"]
mod golden;

mod antigravity_root;
mod blob;
mod changes;
mod checkout_cwd;
mod checkouts;
mod config_get;
mod console_act;
mod daemon_add_identity;
mod daemon_cli;
mod daemon_first_start;
mod daemon_port;
mod daemon_posture;
mod daemon_stop;
mod daemon_way_out;
mod doctor;
mod failure;
mod hook_status;
mod host_peer_key;
mod host_replace_key;
mod install_path;
mod lock_refusal;
mod mutate;
mod seal_bytes;
mod sync;
mod telegram_disable;
mod tls_provider;
mod tray;
mod usage_recovery;
mod vault_cli;
mod vault_cli_run;
mod vault_cli_shell;
mod worktree;
mod worktree_gc;
mod worktree_origin;
