//! The output of a child that can hang.

use std::io::{self, Read};
use std::process::{Child, Output};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Instant;

/// How `child` ended, and all that it said on its piped stdout and stderr. `None`
/// when it did not end before `until`; its process tree is then killed.
pub fn output_until(mut child: Child, until: Option<Instant>) -> io::Result<Option<Output>> {
    let stdout = read_on_a_thread(child.stdout.take());
    let stderr = read_on_a_thread(child.stderr.take());
    let read = both(&stdout, &stderr, until);
    let Some((stdout, stderr)) = read else {
        crate::kill_tree(&mut child);
        return Ok(None);
    };
    Ok(Some(Output {
        status: child.wait()?,
        stdout: stdout?,
        stderr: stderr?,
    }))
}

type Text = io::Result<Vec<u8>>;

fn both(
    stdout: &Receiver<Text>,
    stderr: &Receiver<Text>,
    until: Option<Instant>,
) -> Option<(Text, Text)> {
    Some((text_until(stdout, until)?, text_until(stderr, until)?))
}

fn text_until(pipe: &Receiver<Text>, until: Option<Instant>) -> Option<Text> {
    let text = match until {
        None => pipe.recv().map_err(|_| RecvTimeoutError::Disconnected),
        Some(until) => pipe.recv_timeout(until.saturating_duration_since(Instant::now())),
    };
    match text {
        Ok(text) => Some(text),
        Err(RecvTimeoutError::Timeout) => None,
        Err(RecvTimeoutError::Disconnected) => {
            Some(Err(io::Error::other("the thread that reads a pipe ended")))
        }
    }
}

/// All that `pipe` gives until its end.
fn read_on_a_thread(pipe: Option<impl Read + Send + 'static>) -> Receiver<Text> {
    let (said, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let read = pipe.map_or(Ok(0), |mut pipe| pipe.read_to_end(&mut text));
        if said.send(read.map(|_| text)).is_err() {
            tracing::debug!("the output came after the limit");
        }
    });
    heard
}
