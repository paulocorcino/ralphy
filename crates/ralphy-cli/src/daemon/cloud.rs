//! The storage provider the daemon sends the vault copies to (ADR-0103 D2):
//! Google Drive, when the build carries its client.

use std::path::Path;
use std::sync::Arc;

use ralphy_cloud_storage::CloudStorage;
use ralphy_storage_gdrive::{Client, Endpoints, GoogleDrive};

/// Google Drive over the token file in `store`; `None` when the build has no client.
pub(crate) fn storage(store: &Path) -> Option<Arc<dyn CloudStorage>> {
    let client = Client::embedded()?;
    let token_path = store.join("cloud-storage").join("google-drive.json");
    Some(Arc::new(GoogleDrive::new(
        Endpoints::google(),
        client,
        token_path,
        ralphy_daemon::owner_only::write_owner_only,
    )))
}
