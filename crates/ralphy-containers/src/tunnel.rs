//! The **engine tunnel**: a pooled HTTP client whose every connection is one
//! child process (ADR-0105 D2, D4).

use std::ffi::OsString;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::task::{ready, Context, Poll};
use std::time::Duration;

use bollard::errors::Error as ClientError;
use bollard::BollardRequest;
use hyper::body::Incoming;
use hyper::{Response, Uri};
use hyper_util::client::legacy::connect::{Connected, Connection};
use hyper_util::client::legacy::Client;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite, Join, ReadBuf};
use tokio::process::{ChildStdin, ChildStdout, Command};

use crate::Limits;

mod end;

use end::End;
pub(crate) use end::ProgramFailed;
pub use end::TunnelEnd;

/// The program of a tunnel or of a shell, and its arguments, never a shell line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelCommand {
    program: PathBuf,
    arguments: Vec<OsString>,
}

impl TunnelCommand {
    pub fn new(
        program: impl Into<PathBuf>,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        Self {
            program: program.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }

    /// The program and its arguments, for a terminal.
    pub fn into_parts(self) -> (PathBuf, Vec<OsString>) {
        (self.program, self.arguments)
    }

    /// The same program with `more` arguments after its own.
    pub(crate) fn and(mut self, more: impl IntoIterator<Item = impl Into<OsString>>) -> Self {
        self.arguments.extend(more.into_iter().map(Into::into));
        self
    }

    pub(crate) fn as_std(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.arguments);
        command
    }

    /// `exit` is how long the program may outlive its pipes.
    fn open(&self, exit: Duration) -> io::Result<Tunnel> {
        let mut command = Command::from(self.as_std());
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        ralphy_proc_util::no_window(command.as_std_mut());
        let mut child = command.spawn()?;
        match (child.stdout.take(), child.stdin.take(), child.stderr.take()) {
            (Some(output), Some(input), Some(errors)) => Ok(Tunnel {
                pipes: tokio::io::join(output, input),
                end: End::of(child, errors, exit),
            }),
            _ => Err(io::Error::other("the tunnel has no pipes")),
        }
    }
}

type Answer = Pin<Box<dyn Future<Output = Result<Response<Incoming>, ClientError>> + Send>>;

/// The transport of a client: it reuses an idle tunnel, opens one for each
/// other connection, and closes those that stay idle with no later request.
pub(crate) fn pooled(
    command: TunnelCommand,
    limits: &Limits,
) -> impl Fn(BollardRequest) -> Answer + Send + Sync + 'static {
    let client = Client::builder(TokioExecutor::new())
        .pool_timer(TokioTimer::new())
        .pool_idle_timeout(limits.idle)
        .pool_max_idle_per_host(limits.idle_tunnels)
        .build(Connector {
            command,
            exit: limits.tunnel_exit,
        });
    move |request| {
        let answer = client.request(request);
        Box::pin(async move { answer.await.map_err(ClientError::from) })
    }
}

/// The two pipes of a child. They close when it is dropped, and that ends the
/// child: a killed one would leave its process in the session (spike W6, W9), so
/// only a child that stays is killed.
struct Tunnel {
    pipes: Join<ChildStdout, ChildStdin>,
    end: End,
}

impl Tunnel {
    /// `written`, with the end of the program in place of a broken pipe.
    fn or_end<T>(
        &mut self,
        cx: &mut Context<'_>,
        written: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        let Poll::Ready(Err(broken)) = written else {
            return written;
        };
        let end = ready!(self.end.poll(cx));
        Poll::Ready(Err(end.err().unwrap_or(broken)))
    }
}

#[derive(Clone)]
struct Connector {
    command: TunnelCommand,
    exit: Duration,
}

impl tower_service::Service<Uri> for Connector {
    type Response = TokioIo<Tunnel>;
    type Error = io::Error;
    type Future = std::future::Ready<io::Result<Self::Response>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: Uri) -> Self::Future {
        std::future::ready(self.command.open(self.exit).map(TokioIo::new))
    }
}

impl Connection for Tunnel {
    fn connected(&self) -> Connected {
        Connected::new()
    }
}

impl AsyncRead for Tunnel {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let room = buf.remaining();
        ready!(Pin::new(&mut self.pipes).poll_read(cx, buf))?;
        if buf.remaining() < room || room == 0 {
            return Poll::Ready(Ok(()));
        }
        self.end.poll(cx)
    }
}

impl AsyncWrite for Tunnel {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.pipes).poll_write(cx, bytes);
        self.or_end(cx, written)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let written = Pin::new(&mut self.pipes).poll_flush(cx);
        self.or_end(cx, written)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.pipes).poll_shutdown(cx)
    }
}
