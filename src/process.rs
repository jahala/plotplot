//! A child process, waited for with a limit, and what it answered.

use std::io::Read;
use std::process::Child;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// How often a running child is looked at.
const POLL: Duration = Duration::from_millis(5);

/// What one external command answered: umbel for `doctor --live`, gh for the platform.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    /// The first line with anything on it, which is the program's own word about what
    /// happened; on an umbel timeout the pane snapshot follows it and is read separately.
    pub fn first_line(&self) -> Option<&str> {
        self.stderr
            .lines()
            .chain(self.stdout.lines())
            .map(str::trim)
            .find(|line| !line.is_empty())
    }
}

/// How a child ended.
pub enum Ended {
    /// It exited; `None` when a signal killed it and there is no code to read.
    Exited(Option<i32>),
    /// It was still running at the timeout and was killed.
    TimedOut,
    /// The stem could not wait for it.
    Failed(String),
}

/// Wait for a child, killing it at the deadline.
pub fn wait_until(child: &mut Child, timeout: Duration) -> Ended {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ended::Exited(status.code()),
            Ok(None) => {}
            Err(source) => return Ended::Failed(source.to_string()),
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ended::TimedOut;
        }
        std::thread::sleep(POLL);
    }
}

/// Read one of a child's streams to its end, off the thread that waits for the child.
pub fn reader<R: Read + Send + 'static>(source: Option<R>) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    if let Some(mut source) = source {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = source.read_to_end(&mut bytes);
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    receiver
}

/// What a stream carried, or nothing when the pipe outlived the child that owned it.
pub fn drain(stream: Receiver<String>, deadline: Instant) -> String {
    let left = deadline.saturating_duration_since(Instant::now());
    stream.recv_timeout(left).unwrap_or_default()
}
