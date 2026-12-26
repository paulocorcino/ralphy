//! The output of a child that can hang.

use std::fmt;
use std::io::{self, Read};
use std::process::{Child, ExitStatus, Output};
use std::sync::mpsc::{self, Receiver, RecvError, RecvTimeoutError};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// The room of an output before it grows: a secret is smaller, so no copy of it is left behind.
const FIRST_READ: u64 = 8192;

/// Why [`output_within`] gives no output. The process tree of the child is then killed.
#[derive(Debug)]
pub enum OutputError {
    /// It did not end in time.
    TooSlow,
    /// It wrote more than the cap on its stdout or its stderr.
    TooMuch,
    Io(io::Error),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutputError::TooSlow => f.write_str("did not end in time"),
            OutputError::TooMuch => f.write_str("wrote too much"),
            OutputError::Io(e) => write!(f, "gave no output: {e}"),
        }
    }
}

impl std::error::Error for OutputError {}

/// How `child` ended, and all that it said on its piped stdout and stderr. `None`
/// when it did not end before `until`; its process tree is then killed.
pub fn output_until(child: Child, until: Option<Instant>) -> io::Result<Option<Output>> {
    match output_within(child, until, u64::MAX) {
        Ok(output) => Ok(Some(output)),
        Err(OutputError::TooSlow) => Ok(None),
        Err(OutputError::Io(e)) => Err(e),
        Err(e @ OutputError::TooMuch) => Err(io::Error::other(e)),
    }
}

/// [`output_until`], with at most `cap` bytes on each of the two pipes.
pub fn output_within(
    mut child: Child,
    until: Option<Instant>,
    cap: u64,
) -> Result<Output, OutputError> {
    let ended = read_and_wait(&mut child, until, cap);
    if ended.is_err() {
        crate::kill_tree(&mut child);
    }
    ended
}

fn read_and_wait(
    child: &mut Child,
    until: Option<Instant>,
    cap: u64,
) -> Result<Output, OutputError> {
    let stdout = read_on_a_thread(child.stdout.take(), cap);
    let stderr = read_on_a_thread(child.stderr.take(), cap);
    // The output can hold a secret: it is erased when one of the next steps fails.
    let mut stdout = text_until(&stdout, until, cap)?;
    let mut stderr = text_until(&stderr, until, cap)?;
    let status = status_until(child, until)?;
    Ok(Output {
        status,
        stdout: std::mem::take(&mut *stdout),
        stderr: std::mem::take(&mut *stderr),
    })
}

type Text = io::Result<Zeroizing<Vec<u8>>>;

fn text_until(
    pipe: &Receiver<Text>,
    until: Option<Instant>,
    cap: u64,
) -> Result<Zeroizing<Vec<u8>>, OutputError> {
    let read = match until {
        Some(until) => pipe.recv_timeout(until.saturating_duration_since(Instant::now())),
        None => pipe
            .recv()
            .map_err(|RecvError| RecvTimeoutError::Disconnected),
    };
    let text = match read {
        Ok(text) => text.map_err(OutputError::Io)?,
        Err(RecvTimeoutError::Timeout) => return Err(OutputError::TooSlow),
        Err(RecvTimeoutError::Disconnected) => {
            let ended = io::Error::other("the thread that reads a pipe ended");
            return Err(OutputError::Io(ended));
        }
    };
    if u64::try_from(text.len()).is_ok_and(|len| len <= cap) {
        Ok(text)
    } else {
        Err(OutputError::TooMuch)
    }
}

/// How `child` ended: one that closed its pipes can still run.
fn status_until(child: &mut Child, until: Option<Instant>) -> Result<ExitStatus, OutputError> {
    let Some(until) = until else {
        return child.wait().map_err(OutputError::Io);
    };
    loop {
        if let Some(status) = child.try_wait().map_err(OutputError::Io)? {
            return Ok(status);
        }
        if Instant::now() >= until {
            return Err(OutputError::TooSlow);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// What `pipe` gives until its end, or one byte more than `cap`.
fn read_on_a_thread(pipe: Option<impl Read + Send + 'static>, cap: u64) -> Receiver<Text> {
    let (said, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let most = cap.saturating_add(1);
        let room = usize::try_from(most.min(FIRST_READ)).unwrap_or(0);
        let mut text = Zeroizing::new(Vec::with_capacity(room));
        let read = pipe.map_or(Ok(0), |pipe| pipe.take(most).read_to_end(&mut text));
        if said.send(read.map(|_| text)).is_err() {
            tracing::debug!("the output came after the limit");
        }
    });
    heard
}
