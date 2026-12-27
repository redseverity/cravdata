use crate::config::ResourceLimits;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

struct NativeValidatorWorker {
    memory_budget_mib: usize,
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<std::io::Result<u8>>,
}

impl NativeValidatorWorker {
    fn spawn(memory_budget_mib: usize) -> Result<Self, String> {
        let executable = std::env::current_exe()
            .map_err(|error| format!("could not locate the cravdata executable: {error}"))?;
        let directory = executable
            .parent()
            .ok_or("cravdata executable has no parent directory")?;
        let directory = if directory.file_name().is_some_and(|name| name == "deps") {
            directory
                .parent()
                .ok_or("test executable has no target directory")?
        } else {
            directory
        };
        let worker = directory.join(if cfg!(windows) {
            "cravdata-file-worker.exe"
        } else {
            "cravdata-file-worker"
        });
        let memory_limit_bytes = memory_budget_mib.saturating_mul(1024 * 1024);
        let mut command = Command::new("prlimit");
        command.arg(format!("--as={memory_limit_bytes}")).arg("--");
        if worker.is_file() {
            command.arg(worker);
        } else {
            command.arg(executable).arg("__internal-file-worker");
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start memory-limited native file validator (prlimit is required): {error}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or("native validator stdin unavailable")?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or("native validator stdout unavailable")?;
        let (sender, responses) = mpsc::channel();
        thread::Builder::new()
            .name("cravdata-native-validator-reader".into())
            .spawn(move || {
                loop {
                    let mut response = [0_u8; 1];
                    let result = stdout.read_exact(&mut response).map(|()| response[0]);
                    let failed = result.is_err();
                    if sender.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|error| {
                format!("could not start native validator response reader: {error}")
            })?;
        Ok(Self {
            memory_budget_mib,
            child,
            stdin,
            responses,
        })
    }

    fn request(
        &mut self,
        operation: u8,
        path: &Path,
        password: &str,
        limits: &ResourceLimits,
    ) -> Result<u8, String> {
        let path = path.as_os_str().to_string_lossy();
        let path = path.as_bytes();
        let password = password.as_bytes();
        let path_len = u32::try_from(path.len()).map_err(|_| "target path is too long")?;
        let password_len = u32::try_from(password.len()).map_err(|_| "password is too long")?;
        self.stdin
            .write_all(&[operation])
            .and_then(|()| self.stdin.write_all(&path_len.to_le_bytes()))
            .and_then(|()| self.stdin.write_all(&password_len.to_le_bytes()))
            .and_then(|()| {
                self.stdin
                    .write_all(&limits.max_archive_entries.to_le_bytes())
            })
            .and_then(|()| {
                self.stdin
                    .write_all(&limits.max_entry_uncompressed_bytes.to_le_bytes())
            })
            .and_then(|()| {
                self.stdin
                    .write_all(&limits.max_total_uncompressed_bytes.to_le_bytes())
            })
            .and_then(|()| {
                self.stdin
                    .write_all(&limits.validator_timeout_secs.to_le_bytes())
            })
            .and_then(|()| self.stdin.write_all(path))
            .and_then(|()| self.stdin.write_all(password))
            .and_then(|()| self.stdin.flush())
            .map_err(|error| {
                format!("could not send request to isolated native validator: {error}")
            })?;

        let deadline = Instant::now() + Duration::from_secs(limits.validator_timeout_secs);
        loop {
            if crate::cancellation::is_requested() {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err("native file validation interrupted by user".into());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(format!(
                    "native file validation exceeded the {}-second timeout",
                    limits.validator_timeout_secs
                ));
            }
            match self
                .responses
                .recv_timeout(remaining.min(Duration::from_millis(100)))
            {
                Ok(Ok(response)) => return Ok(response),
                Ok(Err(error)) => {
                    return Err(format!(
                        "isolated native validator exited unexpectedly: {error}"
                    ));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("isolated native validator response channel closed".into());
                }
            }
        }
    }
}

impl Drop for NativeValidatorWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

thread_local! {
    static NATIVE_WORKER: RefCell<Option<NativeValidatorWorker>> = const { RefCell::new(None) };
}

fn request(
    operation: u8,
    path: &Path,
    password: &str,
    limits: &ResourceLimits,
) -> Result<u8, String> {
    NATIVE_WORKER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot
            .as_ref()
            .is_none_or(|worker| worker.memory_budget_mib != limits.memory_budget_mib)
        {
            *slot = Some(NativeValidatorWorker::spawn(limits.memory_budget_mib)?);
        }
        let result = slot
            .as_mut()
            .ok_or_else(|| "native validator initialization failed".to_owned())?
            .request(operation, path, password, limits);
        if result.is_err() {
            *slot = None;
        }
        result
    })
}

fn bool_result(result: u8, error: &str) -> Result<bool, String> {
    match result {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(error.into()),
    }
}

pub fn inspect_pdf(path: &Path, limits: &ResourceLimits) -> Result<bool, String> {
    bool_result(
        request(0, path, "", limits)?,
        "qpdf could not read the PDF; it may be damaged or unsupported",
    )
}
pub fn verify_pdf(path: &Path, password: &str, limits: &ResourceLimits) -> Result<bool, String> {
    bool_result(
        request(1, path, password, limits)?,
        "qpdf failed while validating the PDF",
    )
}
pub fn inspect_archive(path: &Path, limits: &ResourceLimits) -> Result<bool, String> {
    bool_result(
        request(2, path, "", limits)?,
        "libarchive could not inspect the archive or its encryption metadata",
    )
}
pub fn verify_archive(
    path: &Path,
    password: &str,
    limits: &ResourceLimits,
) -> Result<bool, String> {
    bool_result(
        request(3, path, password, limits)?,
        "libarchive failed while validating the archive",
    )
}
pub fn inspect_7z(path: &Path, limits: &ResourceLimits) -> Result<bool, String> {
    bool_result(
        request(4, path, "", limits)?,
        "7z native validator could not inspect the archive",
    )
}
pub fn verify_7z(path: &Path, password: &str, limits: &ResourceLimits) -> Result<bool, String> {
    bool_result(
        request(5, path, password, limits)?,
        "7z native validator failed while validating the archive",
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn native_worker_hard_timeout_stops_a_blocked_archive_open() {
        let executable = std::env::current_exe().unwrap();
        let target_dir = executable.parent().unwrap().parent().unwrap();
        if !target_dir.join("cravdata-file-worker").is_file() {
            return;
        }
        let path =
            std::env::temp_dir().join(format!("cravdata-blocked-{}.fifo", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert!(
            Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let limits = ResourceLimits {
            validator_timeout_secs: 1,
            ..ResourceLimits::default()
        };
        let started = Instant::now();
        let result = inspect_archive(&path, &limits);
        assert!(
            result.is_err(),
            "a FIFO without a writer must hit the hard timeout"
        );
        assert!(started.elapsed() < Duration::from_secs(4));
        let _ = std::fs::remove_file(path);
    }
}
