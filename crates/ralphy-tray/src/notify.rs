//! A desktop with no tray host: the `StatusNotifierWatcher` check and the one
//! desktop notice, over the session D-Bus on Linux (ADR-0097 D9).

use anyhow::Result;

/// The summary of the notice.
const SUMMARY: &str = "Ralphy is running";
/// The body of the notice. It is about the icon, never about runs (ADR-0097 D8).
const BODY: &str = "This desktop shows no tray icons. Install the AppIndicator extension \
                    to see the Ralphy icon. Run ralphy daemon stop to stop Ralphy.";

/// Send the notice that this desktop shows no tray icon.
pub(crate) fn send_notice() -> Result<()> {
    deliver(SUMMARY, BODY)
}

/// Whether a `StatusNotifierWatcher` owns its name on the session bus. No
/// session bus counts as no watcher.
#[cfg(target_os = "linux")]
pub(crate) fn watcher_online() -> bool {
    match linux::watcher_online() {
        Ok(online) => online,
        Err(e) => {
            tracing::warn!("asking D-Bus for a tray host: {e:#}");
            false
        }
    }
}

/// Windows and macOS always have a place for the tray icon.
#[cfg(not(target_os = "linux"))]
pub(crate) fn watcher_online() -> bool {
    true
}

#[cfg(target_os = "linux")]
fn deliver(summary: &str, body: &str) -> Result<()> {
    linux::notify(summary, body)
}

#[cfg(not(target_os = "linux"))]
fn deliver(_summary: &str, _body: &str) -> Result<()> {
    anyhow::bail!("this system sends no desktop notice")
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::time::Duration;

    use anyhow::{Context, Result};
    use zbus::blocking::{connection, Connection};
    use zbus::zvariant::Value;

    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
    /// The server picks how long the notice shows.
    const DEFAULT_TIMEOUT: i32 = -1;
    /// A hung bus server must not hold the tray: a late answer counts as none.
    const CALL_LIMIT: Duration = Duration::from_secs(3);

    fn session_bus() -> Result<Connection> {
        connection::Builder::session()
            .and_then(|builder| builder.method_timeout(CALL_LIMIT).build())
            .context("connecting to the session bus")
    }

    pub(super) fn watcher_online() -> Result<bool> {
        let bus = session_bus()?;
        let reply = bus
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &(WATCHER,),
            )
            .context("asking for the StatusNotifierWatcher")?;
        reply
            .body()
            .deserialize::<bool>()
            .context("reading the answer of NameHasOwner")
    }

    pub(super) fn notify(summary: &str, body: &str) -> Result<()> {
        let bus = session_bus()?;
        let actions: Vec<&str> = Vec::new();
        let hints: HashMap<&str, Value<'_>> = HashMap::new();
        let replaces_id = 0_u32;
        let icon = "";
        bus.call_method(
            Some(NOTIFICATIONS),
            "/org/freedesktop/Notifications",
            Some(NOTIFICATIONS),
            "Notify",
            &(
                "Ralphy",
                replaces_id,
                icon,
                summary,
                body,
                actions,
                hints,
                DEFAULT_TIMEOUT,
            ),
        )
        .context("sending the desktop notice")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
