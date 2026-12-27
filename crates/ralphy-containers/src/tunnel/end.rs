//! Why the program of an engine tunnel ended (ADR-0105 D4).

use std::io;
use std::process::ExitStatus;
use std::task::{ready, Context, Poll};
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt as _};
use tokio::io::AsyncReadExt as _;
use tokio::process::{Child, ChildStderr};

/// How long a tunnel whose pipes ended waits for its program to end too.
const EXIT_WAIT: Duration = Duration::from_secs(1);
/// The part of the error text that is read for its code.
const TEXT_READ: u64 = 64 * 1024;

/// A program that failed. Its text is not kept: it follows the language of the
/// system.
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

/// The last error code in `text`: `wslc` writes it after its message.
fn code_in(text: &str) -> Option<String> {
    let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    words.rev().find(|word| is_code(word)).map(str::to_owned)
}

/// `ERROR_SHARING_VIOLATION`, `WSLC_E_SESSION_NOT_FOUND` or `E_FAIL` (measured
/// with `wslc` 3.0.5).
fn is_code(word: &str) -> bool {
    let named = ["ERROR_", "E_"].iter().any(|start| word.starts_with(start));
    let upper = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    (named || word.contains("_E_")) && word.len() <= 80 && word.chars().all(upper)
}

/// The end of the program of one tunnel, to ask for once its pipes ended.
pub(super) struct End {
    waited: Option<BoxFuture<'static, io::Result<()>>>,
}

impl End {
    /// Reads what `child` says about a failure, and waits for it.
    pub(super) fn of(child: Child, errors: ChildStderr) -> Self {
        let ended = tokio::spawn(end_of(child, errors));
        let waited = async move {
            match tokio::time::timeout(EXIT_WAIT, ended).await {
                Ok(ended) => ended.map_err(io::Error::other)?,
                Err(_still_runs) => Ok(()),
            }
        };
        Self {
            waited: Some(waited.boxed()),
        }
    }

    /// Ready with an error that holds the [`TunnelEnd`] when the program failed.
    pub(super) fn poll(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Some(waited) = self.waited.as_mut() else {
            return Poll::Ready(Ok(()));
        };
        let ended = ready!(waited.poll_unpin(cx));
        self.waited = None;
        Poll::Ready(ended)
    }
}

async fn end_of(mut child: Child, mut errors: ChildStderr) -> io::Result<()> {
    let mut text = Vec::new();
    (&mut errors).take(TEXT_READ).read_to_end(&mut text).await?;
    // A full pipe would stop the program.
    tokio::io::copy(&mut errors, &mut tokio::io::sink()).await?;
    let status = child.wait().await?;
    TunnelEnd::of(status, &text).map_or(Ok(()), |end| Err(io::Error::other(end)))
}
