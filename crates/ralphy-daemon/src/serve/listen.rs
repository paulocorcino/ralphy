//! Serving the bound listeners until the daemon stops.

use std::future::{Future, IntoFuture};
use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};

#[cfg(unix)]
use super::socket;
use super::CONTAINERS_WAIT;
use crate::mux;

/// How long the stop waits for the page sockets after the listeners stop.
/// Each socket ends within `mux::SHUTDOWN_WAIT` of the stop by itself; the
/// extra second covers the end of its channels.
pub(super) const SOCKETS_WAIT: Duration = mux::SHUTDOWN_WAIT.saturating_add(Duration::from_secs(1));

/// How long the stop waits for the requests that are not answered yet. An operation on a
/// container is one, and the extra second is for its reply.
const REQUESTS_WAIT: Duration = CONTAINERS_WAIT.saturating_add(Duration::from_secs(1));

/// Serve until `stop` says stop, then wait, bounded, for the page sockets
/// `sockets` tracks: the caller drops the runtime next, and that would cut
/// their last frames. `after` runs once they ended, and beside the requests that are not
/// answered yet, so that the two waits do not add up.
pub(super) async fn serve_until_stopped(
    tcp: Option<tokio::net::TcpListener>,
    #[cfg(unix)] socket: Option<socket::BoundSocket>,
    app: axum::Router,
    (stop, sockets): (tokio::sync::watch::Receiver<bool>, mux::Drain),
    after: impl Future<Output = ()>,
) -> Result<()> {
    let serving = serve_listeners(
        tcp,
        #[cfg(unix)]
        socket,
        app,
        stop.clone(),
    );
    tokio::pin!(serving);
    // With no listener, or a broken one, the serving ends with no stop.
    let ended = tokio::select! {
        served = &mut serving => Some(served),
        () = stopped(stop) => None,
    };
    let rest = async {
        match ended {
            Some(served) => served,
            None => serving.await,
        }
    };
    let last = async {
        if !sockets.wait(SOCKETS_WAIT).await {
            tracing::debug!("a page socket was still open when the daemon stopped");
        }
        after.await;
    };
    tokio::join!(rest, last).0
}

/// Serve `app` on each listener that is bound until `stop` says stop. A
/// daemon with no listener of a kind serves nothing on it and returns at once.
pub(super) async fn serve_listeners(
    tcp: Option<tokio::net::TcpListener>,
    #[cfg(unix)] socket: Option<socket::BoundSocket>,
    app: axum::Router,
    stop: tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    let served_tcp = async {
        match tcp {
            // The connection's address reaches the audit log (ADR-0074).
            Some(listener) => {
                let app = app.clone();
                let app = app.into_make_service_with_connect_info::<SocketAddr>();
                let serving =
                    axum::serve(listener, app).with_graceful_shutdown(stopped(stop.clone()));
                let served = within_the_stop(serving, stop.clone()).await;
                served.context("serving the daemon listener")
            }
            None => Ok(()),
        }
    };
    #[cfg(unix)]
    {
        let (listener, remove) = match socket.map(socket::BoundSocket::into_parts) {
            Some((listener, remove)) => (Some(listener), Some(remove)),
            None => (None, None),
        };
        let served_socket = async {
            match listener {
                Some(listener) => {
                    let serving = axum::serve(listener, app.clone())
                        .with_graceful_shutdown(stopped(stop.clone()));
                    let served = within_the_stop(serving, stop.clone()).await;
                    served.context("serving the daemon socket")
                }
                None => Ok(()),
            }
        };
        let (tcp_result, socket_result) = tokio::join!(served_tcp, served_socket);
        if let Some(remove) = remove {
            remove();
        }
        tcp_result?;
        socket_result?;
    }
    #[cfg(not(unix))]
    served_tcp.await?;
    Ok(())
}

/// The end of `serving`, or of the time that its last requests have after the stop.
async fn within_the_stop(
    serving: impl IntoFuture<Output = std::io::Result<()>>,
    stop: tokio::sync::watch::Receiver<bool>,
) -> std::io::Result<()> {
    let too_late = async {
        stopped(stop).await;
        tokio::time::sleep(REQUESTS_WAIT).await;
    };
    tokio::select! {
        served = serving.into_future() => served,
        () = too_late => {
            tracing::warn!("a request had no answer yet when the daemon stopped");
            Ok(())
        }
    }
}

/// Resolves when the shutdown watch says stop.
async fn stopped(mut stop: tokio::sync::watch::Receiver<bool>) {
    if let Err(e) = stop.wait_for(|stop| *stop).await {
        // The sender is gone, so nothing can ask for a stop any more.
        tracing::warn!(error = %e, "the shutdown signal is gone; stopping");
    }
}
