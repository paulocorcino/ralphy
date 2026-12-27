//! The files that a container changed, read up to a size limit: a container that
//! writes much has an answer of any size.

use bollard::BollardRequest;
use futures_util::StreamExt as _;
use hyper::http::uri::PathAndQuery;
use hyper::Uri;

use crate::shown::origin::{changes, Change};
use crate::{Engine, EngineCause, EngineError};

const EXPORT: &str = "/export";
const CHANGES: &str = "/changes";

impl Engine {
    /// The changes of the container `id`, and whether some are left out.
    pub(super) async fn changed_files(&self, id: &str) -> Result<(Vec<Change>, bool), EngineError> {
        let most = self.limits().changes;
        let (body, is_cut) = self.call(self.body_of_changes(id, most)).await?;
        // Sorting a long list takes a while, and other answers wait on this thread.
        let read = tokio::task::spawn_blocking(move || changes(&body, is_cut)).await;
        match read {
            Ok(Ok(read)) => Ok(read),
            Ok(Err(_)) | Err(_) => Err(EngineCause::BadAnswer.into()),
        }
    }

    /// The answer in at most `most` bytes, and whether it goes on. `bollard` (0.22)
    /// reads this answer whole, and only that of an export in parts, so this is the
    /// request of an export with the path of the changes.
    async fn body_of_changes(
        &self,
        id: &str,
        most: usize,
    ) -> Result<(Vec<u8>, bool), bollard::errors::Error> {
        let docker = self.docker().clone().with_request_modifier(of_changes);
        let mut parts = docker.export_container(id).boxed();
        let mut body = Vec::new();
        while let Some(part) = parts.next().await {
            body.extend_from_slice(&part?);
            if body.len() > most {
                body.truncate(most);
                return Ok((body, true));
            }
        }
        Ok((body, false))
    }
}

fn of_changes(mut request: BollardRequest) -> BollardRequest {
    if let Some(address) = with_changes(request.uri()) {
        *request.uri_mut() = address;
    }
    request
}

fn with_changes(address: &Uri) -> Option<Uri> {
    let path = address.path().strip_suffix(EXPORT)?;
    let mut parts = address.clone().into_parts();
    parts.path_and_query = PathAndQuery::try_from(format!("{path}{CHANGES}")).ok();
    Uri::from_parts(parts).ok()
}
