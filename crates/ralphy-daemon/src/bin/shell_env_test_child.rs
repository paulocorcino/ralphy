//! Test helper child: prints its environment as `ralphy daemon shell-env` does,
//! so a test can stand in for the real command with no shell script.

fn main() -> anyhow::Result<()> {
    ralphy_daemon::shell_env::print_env(&mut std::io::stdout().lock())
}
