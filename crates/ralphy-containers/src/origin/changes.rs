//! The files that a container changed, read up to a size limit: a container that
//! writes much has an answer of any size.

use crate::shown::origin::{changes, Change};
use crate::{Engine, EngineCause, EngineError};

impl Engine {
    /// The changes of the container `id`, and whether some are left out.
    pub(super) async fn changed_files(&self, id: &str) -> Result<(Vec<Change>, bool), EngineError> {
        let most = self.limits().changes;
        let body = self.raw_body(id, of_changes, most);
        let (body, is_cut) = self.call(body).await?;
        // Sorting a long list takes a while, and other answers wait on this thread.
        let read = tokio::task::spawn_blocking(move || changes(&body, is_cut)).await;
        match read {
            Ok(Ok(read)) => Ok(read),
            Ok(Err(_)) | Err(_) => Err(EngineCause::BadAnswer.into()),
        }
    }
}

fn of_changes(export: &str) -> Option<String> {
    let path = export.strip_suffix("/export")?;
    Some(format!("{path}/changes"))
}
