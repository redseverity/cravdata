use super::{FileSearchError, wait_with_timeout_for};
use std::cell::RefCell;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

pub(super) fn ensure_backend(
    path: &Path,
    limits: &crate::config::ResourceLimits,
) -> Result<(), FileSearchError> {
    let memory_limit = limits.memory_budget_mib.saturating_mul(1024 * 1024);
    let available = Command::new("prlimit")
        .arg(format!("--as={memory_limit}"))
        .arg("--")
        .arg("python3")
        .args(["-c", "import msoffcrypto"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            FileSearchError::Invalid(format!("could not start Python Office backend: {error}"))
        })?;
    let available = wait_with_timeout_for(
        available,
        "Office backend import",
        Duration::from_secs(limits.validator_timeout_secs),
    )
    .map_err(FileSearchError::Invalid)?;
    if !available.status.success() {
        return Err(FileSearchError::Invalid(
            "encrypted Office files require the optional Python package msoffcrypto-tool (install it in the Python environment used by cravdata)".into(),
        ));
    }
    let script = "import sys,msoffcrypto; f=msoffcrypto.OfficeFile(open(sys.argv[1],'rb')); sys.exit(0 if f.is_encrypted() else 3)";
    let preflight = Command::new("prlimit")
        .arg(format!("--as={memory_limit}"))
        .arg("--")
        .arg("python3")
        .arg("-c")
        .arg(script)
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            FileSearchError::Invalid(format!(
                "could not start Office document preflight: {error}"
            ))
        })?;
    let preflight = wait_with_timeout_for(
        preflight,
        "Office document preflight",
        Duration::from_secs(limits.validator_timeout_secs),
    )
    .map_err(FileSearchError::Invalid)?;
    if preflight.status.success() {
        Ok(())
    } else {
        Err(FileSearchError::Invalid(
            "OLE document is not a supported encrypted Office file".into(),
        ))
    }
}

struct OfficeValidatorWorker {
    path: PathBuf,
    max_output_bytes: u64,
    timeout_secs: u64,
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<Result<u8, String>>,
}

impl OfficeValidatorWorker {
    fn spawn(path: &Path, limits: &crate::config::ResourceLimits) -> Result<Self, String> {
        const SCRIPT: &str = r#"import sys,tempfile,msoffcrypto,signal,os
path=sys.argv[1]
MAX_OUTPUT=int(os.environ.get('CRAVDATA_OFFICE_MAX_OUTPUT','1073741824'))
TIMEOUT=int(os.environ.get('CRAVDATA_OFFICE_TIMEOUT','120'))
class LimitedWriter:
 def __init__(self, target): self.target=target; self.written=0
 def write(self, data):
  self.written += len(data)
  if self.written > MAX_OUTPUT: raise ValueError('decrypted Office output limit exceeded')
  return self.target.write(data)
 def seek(self, *args): return self.target.seek(*args)
 def tell(self): return self.target.tell()
def timeout_handler(signum, frame):
 sys.stdout.buffer.write(b'E')
 sys.stdout.buffer.flush()
 sys.exit(124)
signal.signal(signal.SIGALRM, timeout_handler)
while True:
 header=sys.stdin.buffer.read(4)
 if not header: break
 if len(header) != 4: break
 length=int.from_bytes(header,'little')
 if length > 65536: break
 encoded=sys.stdin.buffer.read(length)
 if len(encoded) != length: break
 password=encoded.decode('utf-8')
 signal.alarm(TIMEOUT)
 try:
  with open(path,'rb') as source:
   document=msoffcrypto.OfficeFile(source)
   document.load_key(password=password)
   with tempfile.TemporaryFile() as output: document.decrypt(LimitedWriter(output))
  result=b'1'
 except Exception:
  result=b'0'
 finally:
  signal.alarm(0)
 sys.stdout.buffer.write(result)
 sys.stdout.buffer.flush()
"#;
        let memory_limit = limits.memory_budget_mib.saturating_mul(1024 * 1024);
        let child = Command::new("prlimit")
            .arg(format!("--as={memory_limit}"))
            .arg("--")
            .arg("python3")
            .arg("-u")
            .arg("-c")
            .arg(SCRIPT)
            .arg(path)
            .env(
                "CRAVDATA_OFFICE_MAX_OUTPUT",
                limits.max_total_uncompressed_bytes.to_string(),
            )
            .env(
                "CRAVDATA_OFFICE_TIMEOUT",
                limits.validator_timeout_secs.to_string(),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start the persistent Office validator: {error}"))?;
        Self::from_child(
            path,
            child,
            limits.max_total_uncompressed_bytes,
            limits.validator_timeout_secs,
        )
    }

    fn from_child(
        path: &Path,
        mut child: Child,
        max_output_bytes: u64,
        timeout_secs: u64,
    ) -> Result<Self, String> {
        let stdin = child
            .stdin
            .take()
            .ok_or("Office validator stdin was not available")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Office validator stdout was not available")?;
        let (sender, responses) = mpsc::channel();
        thread::Builder::new()
            .name("cravdata-office-worker-reader".into())
            .spawn(move || {
                let mut stdout = BufReader::new(stdout);
                loop {
                    let mut response = [0_u8; 1];
                    let result = stdout
                        .read_exact(&mut response)
                        .map(|()| response[0])
                        .map_err(|error| error.to_string());
                    let failed = result.is_err();
                    if sender.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|error| format!("could not start Office response reader: {error}"))?;
        Ok(Self {
            path: path.to_path_buf(),
            max_output_bytes,
            timeout_secs,
            child,
            stdin,
            responses,
        })
    }

    #[cfg(test)]
    fn spawn_test(script: &str) -> Result<Self, String> {
        let child = Command::new("python3")
            .args(["-u", "-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        Self::from_child(Path::new("office-worker-test"), child, 1024, 1)
    }

    fn verify(&mut self, password: &str, timeout: Duration) -> Result<bool, String> {
        let encoded = password.as_bytes();
        let length = u32::try_from(encoded.len()).map_err(|_| "Office password is too long")?;
        self.stdin
            .write_all(&length.to_le_bytes())
            .and_then(|()| self.stdin.write_all(encoded))
            .and_then(|()| self.stdin.flush())
            .map_err(|error| format!("could not send password to the Office worker: {error}"))?;
        let response = match self.responses.recv_timeout(timeout) {
            Ok(Ok(response)) => response,
            Ok(Err(message)) => return Err(format!("Office worker response failed: {message}")),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(format!(
                    "Office validator exceeded the {}-second per-candidate timeout",
                    timeout.as_secs()
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Office worker response channel closed".into());
            }
        };
        match response {
            b'1' => Ok(true),
            b'0' => Ok(false),
            b'E' => Err("Office validator reported an internal timeout".into()),
            _ => Err("Office validator returned an invalid response".into()),
        }
    }
}

impl Drop for OfficeValidatorWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

thread_local! {
    static OFFICE_VALIDATOR: RefCell<Option<OfficeValidatorWorker>> = const { RefCell::new(None) };
}

pub(super) fn verify(
    path: &Path,
    password: &str,
    limits: &crate::config::ResourceLimits,
) -> Result<bool, String> {
    OFFICE_VALIDATOR.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|worker| {
            worker.path != path
                || worker.max_output_bytes != limits.max_total_uncompressed_bytes
                || worker.timeout_secs != limits.validator_timeout_secs
        }) {
            *slot = Some(OfficeValidatorWorker::spawn(path, limits)?);
        }
        let result = slot
            .as_mut()
            .ok_or_else(|| "Office validator was not initialized".to_owned())?
            .verify(password, Duration::from_secs(limits.validator_timeout_secs));
        if result.is_err() {
            *slot = None;
            if !crate::cancellation::is_requested() {
                if let Ok(worker) = OfficeValidatorWorker::spawn(path, limits) {
                    *slot = Some(worker);
                }
            }
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn office_worker_protocol_handles_results_crashes_and_timeouts() {
        let script = r#"import sys,time
while True:
 h=sys.stdin.buffer.read(4)
 if not h: break
 n=int.from_bytes(h,'little')
 p=sys.stdin.buffer.read(n).decode()
 if p=='hang': time.sleep(5)
 if p=='crash': sys.exit(9)
 sys.stdout.buffer.write(b'1' if p=='good' else b'0')
 sys.stdout.buffer.flush()
"#;
        let mut worker = OfficeValidatorWorker::spawn_test(script).unwrap();
        assert!(worker.verify("good", Duration::from_secs(1)).unwrap());
        assert!(!worker.verify("bad", Duration::from_secs(1)).unwrap());
        assert!(worker.verify("crash", Duration::from_secs(1)).is_err());

        let mut timed = OfficeValidatorWorker::spawn_test(script).unwrap();
        assert!(timed.verify("hang", Duration::from_millis(30)).is_err());

        let restarted = r#"import sys
while True:
 h=sys.stdin.buffer.read(4)
 if not h: break
 n=int.from_bytes(h,'little')
 sys.stdin.buffer.read(n)
 sys.stdout.buffer.write(b'1')
 sys.stdout.buffer.flush()
"#;
        let mut restarted = OfficeValidatorWorker::spawn_test(restarted).unwrap();
        assert!(restarted.verify("good", Duration::from_secs(1)).unwrap());
    }
}
