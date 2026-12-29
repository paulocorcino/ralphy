//! The wait for an agent that launchd unloads: `launchctl bootout` can return before the agent
//! is gone. Measured on a macOS runner on 2026-12-29: `launchctl print` still found it 70 ms later.

use std::time::{Duration, Instant};

use anyhow::Result;

/// launchd kills an agent that does not end after 20 s (`ExitTimeOut` in launchd.plist(5)).
#[cfg(target_os = "macos")]
const LIMIT: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(50);

/// Wait until launchd has unloaded the agent of the daemon.
#[cfg(target_os = "macos")]
pub fn wait_for_unload() -> Result<()> {
    wait_until_gone(LIMIT, || super::status().map(|status| status.registered))
}

/// Wait until `loaded` says no.
fn wait_until_gone(limit: Duration, mut loaded: impl FnMut() -> Result<bool>) -> Result<()> {
    let start = Instant::now();
    while loaded()? {
        anyhow::ensure!(
            start.elapsed() < limit,
            "launchd still has the daemon's agent after {} seconds",
            limit.as_secs()
        );
        std::thread::sleep(PAUSE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_ends_when_the_agent_is_gone_or_at_the_limit() {
        let mut answers = [true, true, false].into_iter();
        let limit = Duration::from_secs(60);
        wait_until_gone(limit, || {
            Ok(answers.next().expect("no question after a no"))
        })
        .expect("the agent is gone");
        assert_eq!(answers.next(), None, "it asked until the no");

        let stays = wait_until_gone(Duration::ZERO, || Ok(true)).expect_err("the limit");
        assert!(
            stays.to_string().starts_with("launchd still has"),
            "{stays}"
        );
    }
}
