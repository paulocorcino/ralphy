//! Which port the daemon of this account uses.

use std::path::Path;

use ralphy_daemon::pidfile;

/// The port the daemon of `store` was started with, else the default.
pub(crate) fn daemon_port(store: &Path) -> u16 {
    port_from_args(&pidfile::read_args_in(store))
}

/// The port a daemon was started with: `--port N` or `--port=N` in its
/// recorded arguments, else the default.
fn port_from_args(args: &[String]) -> u16 {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let value = match arg.strip_prefix("--port=") {
            Some(v) => Some(v.to_owned()),
            None if arg == "--port" => it.next().cloned(),
            None => None,
        };
        if let Some(port) = value.and_then(|v| v.parse().ok()) {
            return port;
        }
    }
    ralphy_daemon::DEFAULT_PORT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    fn store_with_args(a: &[&str]) -> tempfile::TempDir {
        let store = tempfile::tempdir().unwrap();
        let exe = Path::new("ralphy");
        pidfile::write_in(store.path(), std::process::id(), exe, &args(a)).unwrap();
        store
    }

    #[test]
    fn daemon_port_reads_the_recorded_port() {
        let spaced = store_with_args(&["daemon", "--port", "7300"]);
        assert_eq!(daemon_port(spaced.path()), 7300);
        let equals = store_with_args(&["daemon", "--port=7301"]);
        assert_eq!(daemon_port(equals.path()), 7301);
    }

    #[test]
    fn daemon_port_defaults_to_7257() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(daemon_port(empty.path()), 7257);
        assert_eq!(port_from_args(&args(&["daemon", "--port"])), 7257);
        assert_eq!(port_from_args(&args(&["daemon", "--port", "x"])), 7257);
    }
}
