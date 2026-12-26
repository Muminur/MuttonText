//! Running other programs without waiting for them forever.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

/// How often to check whether a program has finished.
const POLL_INTERVAL: Duration = Duration::from_millis(2);

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("{0} is not installed")]
    NotInstalled(String),
    #[error("{0} could not be run: {1}")]
    NotRun(String, io::Error),
    #[error("{0} failed: {1}")]
    Failed(String, String),
    #[error("{0} did not finish within {1:?}")]
    TimedOut(String, Duration),
}

/// Runs a program and returns what it prints. If it takes longer than `timeout`,
/// it is killed.
pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<String, ProcessError> {
    let not_run = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => ProcessError::NotInstalled(program.into()),
        _ => ProcessError::NotRun(program.into(), e),
    };
    let deadline = Instant::now() + timeout;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_run)?;
    let stdout = child.stdout.take().map(read_in_background);
    let stderr = child.stderr.take().map(read_in_background);

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL_INTERVAL),
            result => {
                // Waiting for a killed program removes it from the process table.
                let _ = child.kill();
                let _ = child.wait();
                result.map_err(not_run)?;
                return Err(ProcessError::TimedOut(program.into(), timeout));
            }
        }
    };
    // Another program that was started by this one may still hold the pipe open.
    let text = |output: Option<Receiver<Vec<u8>>>| {
        let time_left = deadline.saturating_duration_since(Instant::now());
        let bytes = output.and_then(|output| output.recv_timeout(time_left).ok());
        String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
    };
    if !status.success() {
        let message = text(stderr).trim().to_string();
        return Err(ProcessError::Failed(program.into(), message));
    }
    Ok(text(stdout))
}

/// A program that prints a lot waits until somebody reads it, so reading must not
/// start only after the end.
fn read_in_background<R: Read + Send + 'static>(mut stream: R) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = sender.send(bytes);
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    fn run_shell(command: &str, timeout: Duration) -> Result<String, ProcessError> {
        match cfg!(windows) {
            true => run("cmd", &["/C", command], timeout),
            false => run("sh", &["-c", command], timeout),
        }
    }

    #[test]
    fn test_returns_what_the_program_prints() {
        assert_eq!(run_shell("echo hello", LONG).unwrap().trim(), "hello");
    }

    #[test]
    fn test_long_output_does_not_block_the_program() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "x".repeat(300_000)).unwrap();
        let path = file.path().to_str().unwrap();
        let output = match cfg!(windows) {
            true => run("cmd", &["/C", "type", path], LONG),
            false => run("cat", &[path], LONG),
        };
        assert_eq!(output.unwrap().len(), 300_000);
    }

    #[test]
    fn test_failure_contains_the_message_of_the_program() {
        let error = run_shell("echo went wrong>&2&& exit 3", LONG).unwrap_err();
        assert!(matches!(error, ProcessError::Failed(..)), "{error}");
        assert!(error.to_string().contains("went wrong"), "{error}");
    }

    #[test]
    fn test_missing_program() {
        let error = run("muttontext-no-such-program", &[], LONG).unwrap_err();
        assert!(matches!(error, ProcessError::NotInstalled(_)), "{error}");
        assert!(error.to_string().contains("muttontext-no-such-program"));
    }

    #[test]
    fn test_program_that_hangs_is_killed() {
        let started = Instant::now();
        let timeout = Duration::from_millis(50);
        let result = match cfg!(windows) {
            true => run("ping", &["-n", "60", "127.0.0.1"], timeout),
            false => run("sleep", &["60"], timeout),
        };
        assert!(
            matches!(result, Err(ProcessError::TimedOut(..))),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(30));
    }
}
