//! Writing and removing the Telegram config of a daemon store: the one writer
//! that `ralphy telegram` and the Settings routes share (ADR-0085, amendment
//! of 2026-11-07, B4). The bot token goes to its own sealed file, never to the
//! settings (ADR-0109 D2).

use std::path::Path;

use anyhow::Result;
use ralphy_telegram::config::TelegramConfig;

use super::{config_path_in, legacy, token_in_settings};

/// Write `cfg`: its settings to `path` and its token to the sealed file
/// beside it, both owner-only, creating their folder.
pub fn save_to(cfg: &TelegramConfig, path: &Path) -> Result<()> {
    let settings = cfg.settings_text()?;
    token_in_settings().save(path, Some(cfg.token.as_bytes()), Some(&settings))?;
    Ok(())
}

/// Remove the config of `store` with its token, and the old file `old` when `store` is the
/// operator's store, so the removed bot is not copied back. A missing file
/// is success.
pub fn remove_in(store: &Path, old: &Path, operator_store: Option<&Path>) -> Result<()> {
    token_in_settings().save(&config_path_in(store), None, None)?;
    legacy::remove_legacy(store, old, operator_store)?;
    Ok(())
}

/// [`remove_in`] for `store`, with the old file and the operator's store of
/// this machine.
pub fn remove_from(store: &Path) -> Result<()> {
    let old = ralphy_telegram::config::legacy_path()?;
    remove_in(store, &old, crate::auth::os_default_store().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sealed::Secret;

    /// The token goes to its own file. Both files are owner-only on every
    /// platform: a protected DACL on Windows, mode `0o600` elsewhere.
    #[test]
    fn the_saved_config_is_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ralphy").join("config.toml");
        let cfg = TelegramConfig {
            token: "bot-token".into(),
            chat_id: Some(7),
        };
        save_to(&cfg, &path).unwrap();
        assert!(crate::owner_only::is_owner_only(&path).unwrap());
        let token = Secret::TelegramToken.path_in(path.parent().unwrap());
        assert!(crate::owner_only::is_owner_only(&token).unwrap());
        assert_eq!(std::fs::read(&token).unwrap(), b"bot-token");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "chat_id = 7\n");
        let read = crate::telegram_state::config_at(&path, None).unwrap();
        assert_eq!(read, Some(cfg));
    }

    /// `disable` removes the store's config and the old copy, or the next start
    /// would copy the removed bot back.
    #[test]
    fn disable_removes_both_configs() {
        let root = tempfile::tempdir().unwrap();
        let store = root.path().join("store");
        std::fs::create_dir(&store).unwrap();
        let old = root.path().join("config.toml");
        std::fs::write(config_path_in(&store), "token = \"t\"\n").unwrap();
        std::fs::write(&old, "token = \"t\"\n").unwrap();
        remove_in(&store, &old, Some(&store)).unwrap();
        assert!(!config_path_in(&store).exists());
        assert!(!old.exists(), "the old copy goes too");
        remove_in(&store, &old, Some(&store)).expect("nothing left is success");
    }
}
