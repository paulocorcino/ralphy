//! Registry and hash-project config stamps for the existing store observation.

use std::path::Path;

use super::store_stamp;
use crate::registry;

pub(super) fn stamp(path: &Path) -> String {
    let stamp = store_stamp(path);
    let registry = match registry::load_from(path) {
        Ok(registry) => registry,
        Err(error) => return format!("{stamp}\n{error}"),
    };
    let mut stamps = vec![stamp];
    for (slug, entry) in registry.repos {
        if !registry::is_hash_key(entry.project_identity(&slug)) {
            continue;
        }
        let config = ralphy_git_read::git_dir(Path::new(&entry.path))
            .and_then(|dir| ralphy_git_read::common_dir(&dir))
            .map(|dir| dir.join("config"));
        let config_stamp = config
            .as_deref()
            .map_or_else(|| "git directory unavailable".to_owned(), store_stamp);
        stamps.push(format!("{slug}:{config_stamp}"));
    }
    stamps.join("\n")
}
