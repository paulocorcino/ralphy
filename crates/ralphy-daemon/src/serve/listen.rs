//! Serving the bound listeners until the daemon stops.

use std::net::SocketAddr;

use anyhow::{Context, Result};

#[cfg(unix)]
use super::socket;
use crate::mux;

/// How long the stop waits for the page sockets after the listeners stop.
/// Each socket ends within `mux::SHUTDOWN_WAIT` of the stop by itself; the
/// extra second covers the end of its channels.
pub(super) const SOCKETS_WAIT: std::time::Duration =
    mux::SHUTDOWN_WAIT.saturating_add(std::time::Duration::from_secs(1));

/// Serve until `stop` says stop, then wait, bounded, for the page sockets
/// `drain` tracks: the caller drops the runtime next, and that would cut
/// their last frames.
pub(super) async fn serve_until_stopped(
    tcp: Option<tokio::net::TcpListener>,
    #[cfg(unix)] socket: Option<socket::BoundSocket>,
    app: axum::Router,
    stop: tokio::sync::watch::Receiver<bool>,
    drain: mux::Drain,
) -> Result<()> {
    let served = serve_listeners(
        tcp,
        #[cfg(unix)]
        socket,
        app,
        stop,
    )
    .await;
    if !drain.wait(SOCKETS_WAIT).await {
        tracing::debug!("a page socket was still open when the daemon stopped");
    }
    served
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
            Some(listener) => axum::serve(
                listener,
                app.clone()
                    .into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(stopped(stop.clone()))
            .await
            .context("serving the daemon listener"),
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
                Some(listener) => axum::serve(listener, app.clone())
                    .with_graceful_shutdown(stopped(stop.clone()))
                    .await
                    .context("serving the daemon socket"),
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

/// Resolves when the shutdown watch says stop.
async fn stopped(mut stop: tokio::sync::watch::Receiver<bool>) {
    if let Err(e) = stop.wait_for(|stop| *stop).await {
        // The sender is gone, so nothing can ask for a stop any more.
        tracing::warn!(error = %e, "the shutdown signal is gone; stopping");
    }
}
