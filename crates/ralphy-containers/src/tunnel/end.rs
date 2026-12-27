//! Why the program of an engine tunnel ended (ADR-0105 D4).

use std::io;
use std::process::ExitStatus;
use std::task::{ready, Context, Poll};
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt as _};
use tokio::io::AsyncReadExt as _;
use tokio::process::{Child, ChildStderr};
use tokio::sync::oneshot;

use crate::EngineText;

/// How long a tunnel whose pipes ended waits for its program to end too.
const EXIT_WAIT: Duration = Duration::from_secs(1);
/// The part of the error text that is read for its code.
const TEXT_READ: u64 = 64 * 1024;

/// How a program failed. Its text follows the language of the system, so only the
/// code in it is read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TunnelEnd {
    /// The error code in its text, such as `WSLC_E_SESSION_NOT_FOUND`.
    #[error("{0}")]
    Code(String),
    #[error("exit code {0}")]
    Exit(i32),
}

impl TunnelEnd {
    /// `None` for a program that ended well.
    pub(crate) fn of(status: ExitStatus, text: &[u8]) -> Option<Self> {
        if status.success() {
            return None;
        }
        let code = code_in(&String::from_utf8_lossy(text));
        // A signal ends a program with no exit code.
        Some(code.map_or_else(|| Self::Exit(status.code().unwrap_or(-1)), Self::Code))
    }
}

/// The failure of a tunnel with the words of its program, which its `Display` does
/// not show.
#[derive(Debug, thiserror::Error)]
#[error("{end}")]
pub(crate) struct ProgramFailed {
    pub(crate) end: TunnelEnd,
    pub(crate) text: Option<EngineText>,
}

/// The last error code in `text`: `wslc` writes it after its message.
fn code_in(text: &str) -> Option<String> {
    let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    words.rev().find(|word| is_code(word)).map(str::to_owned)
}

/// `ERROR_SHARING_VIOLATION`, `WSLC_E_SESSION_NOT_FOUND`, `E_FAIL` or `WSAEADDRINUSE`
/// (measured with `wslc` 3.0.5).
fn is_code(word: &str) -> bool {
    let named = ["ERROR_", "E_", "WSAE"]
        .iter()
        .any(|start| word.starts_with(start));
    let upper = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    (named || word.contains("_E_")) && word.len() <= 80 && word.chars().all(upper)
}

/// The end of the program of one tunnel, to ask for once its pipes ended. The
/// tunnel drops it after them, and that starts the time the program has to end.
pub(super) struct End {
    _open: oneshot::Sender<()>,
    waited: Option<BoxFuture<'static, io::Result<()>>>,
}

impl End {
    /// Reads what `child` says about a failure, and waits for it. One that still
    /// runs `exit` after its pipes are closed is killed.
    pub(super) fn of(child: Child, errors: ChildStderr, exit: Duration) -> Self {
        let (open, closed) = oneshot::channel();
        let ended = tokio::spawn(end_within(child, errors, closed, exit));
        let waited = async move {
            match tokio::time::timeout(EXIT_WAIT, ended).await {
                Ok(ended) => ended.map_err(io::Error::other)?,
                Err(_still_runs) => Ok(()),
            }
        };
        Self {
            _open: open,
            waited: Some(waited.boxed()),
        }
    }

    /// Ready with an error that holds the [`ProgramFailed`] when the program failed.
    pub(super) fn poll(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Some(waited) = self.waited.as_mut() else {
            return Poll::Ready(Ok(()));
        };
        let ended = ready!(waited.poll_unpin(cx));
        self.waited = None;
        Poll::Ready(ended)
    }
}

async fn end_within(
    mut child: Child,
    errors: ChildStderr,
    closed: oneshot::Receiver<()>,
    exit: Duration,
) -> io::Result<()> {
    let too_late = async {
        // Nothing is sent: the other half is dropped with the pipes.
        let _dropped = closed.await;
        tokio::time::sleep(exit).await;
    };
    tokio::select! {
        ended = end_of(&mut child, errors) => return ended,
        () = too_late => {}
    }
    log::warn!("the program of an engine tunnel did not end, so it was killed");
    child.kill().await
}

async fn end_of(child: &mut Child, mut errors: ChildStderr) -> io::Result<()> {
    let mut text = Vec::new();
    (&mut errors).take(TEXT_READ).read_to_end(&mut text).await?;
    // A full pipe would stop the program.
    tokio::io::copy(&mut errors, &mut tokio::io::sink()).await?;
    let status = child.wait().await?;
    let Some(end) = TunnelEnd::of(status, &text) else {
        return Ok(());
    };
    let text = EngineText::of(&String::from_utf8_lossy(&text));
    Err(io::Error::other(ProgramFailed { end, text }))
}
