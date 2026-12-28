//! A `GET` that `bollard` (0.22) has no call for, or reads wrong. It is the request of
//! an export, the one answer that it gives in parts, at another path.

use bollard::errors::Error as ClientError;
use bollard::BollardRequest;
use futures_util::StreamExt as _;
use hyper::http::uri::PathAndQuery;
use hyper::Uri;

use crate::Engine;

impl Engine {
    /// The answer in at most `most` bytes, and whether it goes on. `id` is the container
    /// of the export, and `path_of` gives the path to ask in place of its one.
    pub(crate) async fn raw_body(
        &self,
        id: &str,
        path_of: fn(&str) -> Option<String>,
        most: usize,
    ) -> Result<(Vec<u8>, bool), ClientError> {
        let ask = move |request| at(request, path_of);
        let docker = self.docker().clone().with_request_modifier(ask);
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

/// A request whose path stays as it was is an export, which answers no JSON.
fn at(mut request: BollardRequest, path_of: fn(&str) -> Option<String>) -> BollardRequest {
    if let Some(address) = moved(request.uri(), path_of) {
        *request.uri_mut() = address;
    }
    request
}

fn moved(address: &Uri, path_of: fn(&str) -> Option<String>) -> Option<Uri> {
    let path = path_of(address.path())?;
    let mut parts = address.clone().into_parts();
    parts.path_and_query = PathAndQuery::try_from(path).ok();
    Uri::from_parts(parts).ok()
}
