//! The setting of the idle-time trigger: on or off, and the idle time.

use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use crate::console_settings;

const ON_KEY: &str = "automatic_sleep";
const MINUTES_KEY: &str = "sleep_after_minutes";

/// The idle time a daemon proposes, in minutes.
const DEFAULT_MINUTES: u32 = 60;
/// The idle times the operator can choose: 10 minutes to 7 days.
const MINUTES: std::ops::RangeInclusive<u32> = 10..=7 * 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Setting {
    pub(crate) on: bool,
    minutes: u32,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            on: false,
            minutes: DEFAULT_MINUTES,
        }
    }
}

impl Setting {
    /// `None` when `minutes` is not an idle time the operator can choose.
    pub(crate) fn new(on: bool, minutes: u32) -> Option<Self> {
        MINUTES.contains(&minutes).then_some(Self { on, minutes })
    }

    pub(crate) fn minutes(self) -> u32 {
        self.minutes
    }

    pub(crate) fn idle_time(self) -> Duration {
        Duration::from_secs(u64::from(self.minutes) * 60)
    }

    /// The setting in the store `store`. A value that is not valid is the default.
    pub(crate) fn load(store: &Path) -> Self {
        let table = console_settings::read(store);
        let on = table.get(ON_KEY).and_then(toml::Value::as_bool);
        let minutes = table
            .get(MINUTES_KEY)
            .and_then(toml::Value::as_integer)
            .and_then(|m| u32::try_from(m).ok())
            .unwrap_or(DEFAULT_MINUTES);
        Self::new(on.unwrap_or(false), minutes).unwrap_or_default()
    }

    pub(crate) fn save(self, store: &Path) -> Result<()> {
        let values = [
            (ON_KEY, toml::Value::Boolean(self.on)),
            (MINUTES_KEY, toml::Value::Integer(i64::from(self.minutes))),
        ];
        console_settings::store(store, values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_off_at_first_and_keeps_the_other_console_settings() {
        let dir = tempfile::tempdir().expect("a temporary store");
        assert_eq!(Setting::load(dir.path()), Setting::default());
        assert!(!Setting::default().on);

        console_settings::store(dir.path(), [("survey", toml::Value::Boolean(true))])
            .expect("the survey setting is stored");
        let setting = Setting::new(true, 90).expect("90 minutes is a valid time");
        setting.save(dir.path()).expect("the setting is stored");
        assert_eq!(Setting::load(dir.path()), setting);
        let table = console_settings::read(dir.path());
        assert_eq!(table.get("survey"), Some(&toml::Value::Boolean(true)));
    }

    #[test]
    fn the_idle_time_is_from_ten_minutes_to_seven_days() {
        let valid = |minutes| Setting::new(true, minutes).is_some();
        assert_eq!(
            [9, 10, 10_080, 10_081].map(valid),
            [false, true, true, false]
        );
    }
}
