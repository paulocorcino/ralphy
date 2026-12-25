//! The storage provider the daemon sends the vault copies to (ADR-0103 D2):
//! Google Drive, when the build carries its client.

use std::path::Path;
use std::sync::Arc;

use anyhow::anyhow;
use ralphy_cloud_storage::CloudStorage;
use ralphy_daemon::sealed::{open_sealed, remove_sealed, seal_owner_only, Secret};
use ralphy_storage_gdrive::{Client, Endpoints, GoogleDrive, ReadSecret, WriteSecret};

/// Google Drive over the sealed token of `store`; `None` when the build has no client. A token
/// that does not open reaches the adapter as an error, with the words a person reads.
pub(crate) fn storage(store: &Path) -> Option<Arc<dyn CloudStorage>> {
    let client = Client::embedded()?;
    let (read_in, write_in) = (store.to_owned(), store.to_owned());
    let read: ReadSecret = Box::new(move || {
        let token = open_sealed(&read_in, &Secret::DriveToken).map_err(|e| anyhow!(e.advice()))?;
        Ok(token.map(|bytes| bytes.to_vec()))
    });
    let write: WriteSecret = Box::new(move |bytes| {
        match bytes {
            Some(bytes) => seal_owner_only(&write_in, &Secret::DriveToken, bytes),
            None => remove_sealed(&write_in, &Secret::DriveToken),
        }
        .map_err(|e| anyhow!(e.advice()))
    });
    Some(Arc::new(GoogleDrive::new(
        Endpoints::google(),
        client,
        read,
        write,
    )))
}
