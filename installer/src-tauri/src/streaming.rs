//! Worker IO only. No authorization, deadline, worker termination or source paths.
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
};
#[derive(Debug)]
pub(crate) struct StreamResult {
    pub status: std::process::ExitStatus,
    pub capture_complete: bool,
}
#[derive(Debug)]
pub(crate) enum StreamFailure {
    Spawn(std::io::Error),
    AfterSpawn(std::io::Error),
}

impl std::fmt::Display for StreamFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn(error) | Self::AfterSpawn(error) => error.fmt(f),
        }
    }
}
pub(crate) fn stream(
    mut cmd: Command,
    mut on_line: impl FnMut(String),
    input: Option<Vec<u8>>,
) -> Result<StreamResult, StreamFailure> {
    if input.as_ref().is_some_and(|bytes| bytes.len() > 262_144) {
        return Err(StreamFailure::Spawn(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "The reviewed project list is too large. Review setup again.",
        )));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|error| {
        StreamFailure::Spawn(std::io::Error::new(
            error.kind(),
            format!("Could not start the provisioning process: {error}"),
        ))
    })?;
    let writer = input.map(|bytes| {
        let mut pipe = child
            .stdin
            .take()
            .expect("Provisioning stdin was configured as a pipe");
        std::thread::spawn(move || {
            use std::io::Write;
            pipe.write_all(&bytes)
            // Dropping closes stdin before waiting; no worker is timed out/killed.
        })
    });
    let (tx, rx) = mpsc::channel();
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let a = tx.clone();
    let first = std::thread::spawn(move || {
        let mut complete = true;
        for line in BufReader::new(out).split(b'\n') {
            if let Ok(bytes) = line {
                if std::str::from_utf8(&bytes).is_err() {
                    complete = false;
                }
                let s = String::from_utf8_lossy(&bytes)
                    .trim_end_matches('\r')
                    .to_owned();
                if a.send(s).is_err() {
                    return false;
                }
            } else {
                return false;
            }
        }
        complete
    });
    let second = std::thread::spawn(move || {
        let mut complete = true;
        for line in BufReader::new(err).split(b'\n') {
            if let Ok(bytes) = line {
                if std::str::from_utf8(&bytes).is_err() {
                    complete = false;
                }
                let s = String::from_utf8_lossy(&bytes)
                    .trim_end_matches('\r')
                    .to_owned();
                if tx.send(s).is_err() {
                    return false;
                }
            } else {
                return false;
            }
        }
        complete
    });
    for line in rx {
        on_line(line);
    }
    let first_complete = first.join().unwrap_or(false);
    let second_complete = second.join().unwrap_or(false);
    let input_error = writer.and_then(|writer| {
        writer
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("Project input writer stopped")))
            .err()
    });
    child
        .wait()
        .map(|status| StreamResult {
            status,
            capture_complete: first_complete && second_complete,
        })
        .map_err(|error| {
            StreamFailure::AfterSpawn(std::io::Error::new(
                error.kind(),
                format!("Could not confirm provisioning process completion: {error}"),
            ))
        })
        .and_then(|result| match input_error {
            Some(error) => Err(StreamFailure::AfterSpawn(error)),
            None => Ok(result),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frozen_reader_command() -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        let module = module_path!().split_once("::").unwrap().1;
        cmd.args([
            "--exact",
            &format!("{module}::frozen_input_receiver_probe"),
            "--nocapture",
        ])
        .env("SDE_TEST_FROZEN_INPUT_READER", "1");
        cmd
    }
    #[test]
    fn frozen_input_receiver_probe() {
        if std::env::var_os("SDE_TEST_FROZEN_INPUT_READER").is_some() {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::io::stdin().read_to_end(&mut bytes).unwrap();
            println!("FROZEN_PIPE_BYTES:{}", bytes.len());
        }
    }
    #[test]
    fn frozen_profile_transport_closes_input_and_retains_complete_output() {
        let mut lines = Vec::new();
        let result = stream(
            frozen_reader_command(),
            |line| lines.push(line),
            Some(vec![b'x'; 131072]),
        )
        .unwrap();
        assert!(result.status.success());
        assert!(result.capture_complete);
        assert!(lines
            .iter()
            .any(|line| line.contains("FROZEN_PIPE_BYTES:131072")));
    }
    #[test]
    fn oversized_frozen_data_is_refused_before_any_worker_is_spawned() {
        let mut lines = Vec::new();
        let error = stream(
            frozen_reader_command(),
            |line| lines.push(line),
            Some(vec![b'x'; 262145]),
        )
        .unwrap_err();
        assert!(error.to_string().contains("too large"));
        assert!(lines.is_empty());
    }
}
