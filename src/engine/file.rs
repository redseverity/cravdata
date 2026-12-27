use libarchive2::ReadArchive;
use qpdf::{QPdf, QPdfErrorCode};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::{candidate::CandidateSpace, checkpoint, executor::execute_batch, progress::Progress};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Pdf,
    Archive,
    Rar,
    SevenZip,
    Office,
}
impl FileFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Archive => "archive",
            Self::Rar => "RAR archive",
            Self::SevenZip => "7z archive",
            Self::Office => "Office document",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileSearchConfig {
    pub path: String,
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub threads: usize,
    pub checkpoint_path: Option<String>,
    pub quiet: bool,
}

#[derive(Debug, Clone)]
pub struct FileSearchReport {
    pub found: Option<String>,
    pub tested: u128,
    pub keyspace: u128,
    pub elapsed_nanos: u128,
    pub workers: usize,
    pub resumed_from: u128,
    pub format: FileFormat,
}

#[derive(Debug)]
pub enum FileSearchError {
    Invalid(String),
    Candidate(String),
    Checkpoint(String),
    Worker(String),
    Overflow,
    Io(std::io::Error),
}
impl std::fmt::Display for FileSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(value)
            | Self::Candidate(value)
            | Self::Checkpoint(value)
            | Self::Worker(value) => f.write_str(value),
            Self::Overflow => f.write_str("search counter exceeds u128 capacity"),
            Self::Io(error) => write!(f, "file I/O error: {error}"),
        }
    }
}
impl std::error::Error for FileSearchError {}

pub fn search(config: &FileSearchConfig) -> Result<FileSearchReport, FileSearchError> {
    let requested_path = PathBuf::from(&config.path);
    let path = fs::canonicalize(&requested_path).map_err(|error| {
        FileSearchError::Invalid(format!(
            "target file does not exist or cannot be accessed: {}: {error}",
            requested_path.display()
        ))
    })?;
    let metadata = fs::metadata(&path).map_err(|error| {
        FileSearchError::Invalid(format!(
            "target file does not exist or cannot be accessed: {}: {error}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(FileSearchError::Invalid(
            "target path is not a regular file".into(),
        ));
    }
    if metadata.len() == 0 {
        return Err(FileSearchError::Invalid("target file is empty".into()));
    }
    let fingerprint = checkpoint::file_fingerprint(&path)
        .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?;
    let format = detect_format(&path)?;
    let space = CandidateSpace::new(&config.charset, config.min_len, config.max_len)
        .map_err(|error| FileSearchError::Candidate(error.to_string()))?;
    let checkpoint_path = config.checkpoint_path.as_deref().map(PathBuf::from);
    if let Some(cp) = checkpoint_path.as_deref() {
        if fs::canonicalize(cp).ok() == fs::canonicalize(&path).ok() {
            return Err(FileSearchError::Invalid(
                "checkpoint path must not point to the target file".into(),
            ));
        }
    }
    let _checkpoint_lock = checkpoint_path
        .as_deref()
        .map(checkpoint::CheckpointLock::acquire)
        .transpose()
        .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?;
    let mut next = if let Some(cp) = checkpoint_path.as_deref().filter(|value| value.exists()) {
        checkpoint::load(
            cp,
            "file",
            &format!(
                "{}:{}:{}:{}",
                fingerprint, config.charset, config.min_len, config.max_len
            ),
            space.size(),
        )
        .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?
    } else {
        0
    };
    let resumed_from = next;
    let workers = config
        .threads
        .clamp(1, crate::limits::MAX_WORKERS)
        .min(space.size().min(crate::limits::CHECKPOINT_BATCH_SIZE) as usize)
        .max(1);
    let started = Instant::now();
    let mut progress = Progress::new(config.quiet, next);
    let mut found = None;
    let mut tested_this_run = 0_u128;

    while next < space.size() {
        let end = next
            .saturating_add(crate::limits::CHECKPOINT_BATCH_SIZE)
            .min(space.size());
        let batch = execute_batch(&space, next, end, workers, &|candidate| {
            verify(&path, format, candidate)
        })
        .map_err(|error| match error {
            super::executor::BatchError::Validator(message) => FileSearchError::Invalid(message),
            other => FileSearchError::Worker(other.to_string()),
        })?;
        tested_this_run = tested_this_run
            .checked_add(batch.tested)
            .ok_or(FileSearchError::Overflow)?;
        next = end;
        progress.update(resumed_from + tested_this_run, space.size());
        if batch.found.is_some() {
            found = batch.found;
            break;
        }
        if let Some(cp) = checkpoint_path.as_deref() {
            checkpoint::save(
                cp,
                "file",
                &format!(
                    "{}:{}:{}:{}",
                    fingerprint, config.charset, config.min_len, config.max_len
                ),
                space.size(),
                next,
            )
            .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?;
        }
    }
    progress.finish();
    let final_fingerprint = checkpoint::file_fingerprint(&path)
        .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?;
    if final_fingerprint != fingerprint {
        return Err(FileSearchError::Invalid(
            "target file changed while the search was running; checkpoint was retained".into(),
        ));
    }
    if let Some(cp) = checkpoint_path.as_deref() {
        if found.is_some() || next >= space.size() {
            remove_checkpoint(cp);
        }
    }
    let tested = tested_this_run;
    Ok(FileSearchReport {
        found,
        tested,
        keyspace: space.size(),
        elapsed_nanos: started.elapsed().as_nanos(),
        workers,
        resumed_from,
        format,
    })
}

fn detect_format(path: &Path) -> Result<FileFormat, FileSearchError> {
    let mut file = File::open(path).map_err(FileSearchError::Io)?;
    let mut signature = [0_u8; 8];
    let count = file.read(&mut signature).map_err(FileSearchError::Io)?;
    if count >= 5 && &signature[..5] == b"%PDF-" {
        match QPdf::read(path) {
            Ok(document) if document.is_encrypted() => return Ok(FileFormat::Pdf),
            Ok(_) => {
                return Err(FileSearchError::Invalid(
                    "PDF is not encrypted; no password recovery is necessary".into(),
                ));
            }
            Err(error) if error.error_code() == QPdfErrorCode::InvalidPassword => {
                return Ok(FileFormat::Pdf);
            }
            Err(error) => {
                return Err(FileSearchError::Invalid(format!(
                    "qpdf could not read the PDF; the file may be damaged or unsupported: {error}"
                )));
            }
        }
    }
    if count >= 6 && &signature[..6] == b"7z\xBC\xAF'\x1C" {
        return detect_7z(path);
    }
    if count >= 7
        && (&signature[..7] == b"Rar!\x1A\x07\x00" || &signature[..7] == b"Rar!\x1A\x07\x01")
    {
        return detect_rar(path);
    }
    if count == 8 && signature == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        ensure_office_backend(path)?;
        return Ok(FileFormat::Office);
    }
    let known_archive = is_known_archive_signature(path)?;
    let mut archive = match ReadArchive::open(path) {
        Ok(archive) => archive,
        Err(error) if known_archive => {
            return Err(FileSearchError::Invalid(format!(
                "recognized archive could not be opened by the installed libarchive backend: {error}"
            )));
        }
        Err(_) => {
            return Err(FileSearchError::Invalid(
                "unsupported file format; no validator is available for this file type".into(),
            ));
        }
    };
    let mut encrypted = archive.has_data_block();
    let mut entries = 0_u64;
    loop {
        let entry_encrypted = {
            let entry = match archive.next_entry() {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(error) => {
                    return Err(FileSearchError::Invalid(format!(
                        "archive headers could not be read by libarchive: {error}"
                    )));
                }
            };
            entries += 1;
            entry.is_encrypted() || entry.is_data_encrypted() || entry.is_metadata_encrypted()
        };
        encrypted |= entry_encrypted || archive.has_data_block();
        if encrypted {
            break;
        }
        archive
            .skip_data()
            .map_err(|_| FileSearchError::Invalid("archive data could not be inspected".into()))?;
    }
    encrypted |= archive.has_data_block();
    if entries == 0 {
        return Err(FileSearchError::Invalid("archive contains no readable entries; encrypted headers or an unsupported archive variant may be present".into()));
    }
    if !encrypted && !known_archive {
        return Err(FileSearchError::Invalid(
            "file format is not recognized as a supported encrypted archive".into(),
        ));
    }
    if !encrypted && known_archive {
        return Err(FileSearchError::Invalid(
            "archive is not encrypted; no password recovery is necessary".into(),
        ));
    }
    Ok(FileFormat::Archive)
}

fn is_known_archive_signature(path: &Path) -> Result<bool, FileSearchError> {
    let mut file = File::open(path).map_err(FileSearchError::Io)?;
    let mut header = [0_u8; 265];
    let count = file.read(&mut header).map_err(FileSearchError::Io)?;
    let bytes = &header[..count];
    Ok(bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
        || bytes.starts_with(b"Rar!\x1A\x07\x00")
        || bytes.starts_with(b"Rar!\x1A\x07\x01\x00")
        || bytes.starts_with(b"MSCF")
        || bytes.starts_with(b"\x1F\x8B")
        || bytes.starts_with(b"BZh")
        || bytes.starts_with(b"\xFD7zXZ\x00")
        || bytes.get(257..262).is_some_and(|magic| magic == b"ustar"))
}

fn detect_rar(path: &Path) -> Result<FileFormat, FileSearchError> {
    ensure_tool(
        "unrar",
        &[],
        "RAR validation requires the unrar command-line backend in PATH",
    )?;
    let output = Command::new("unrar")
        .args(["t", "-idq", "-p-"])
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(FileSearchError::Io)?;
    match output.code() {
        Some(11) => Ok(FileFormat::Rar),
        Some(0) => Err(FileSearchError::Invalid(
            "RAR archive is not encrypted; no password recovery is necessary".into(),
        )),
        _ => Err(FileSearchError::Invalid(
            "unrar could not inspect this RAR archive or its encryption method is unsupported"
                .into(),
        )),
    }
}

fn verify_rar(path: &Path, password: &str) -> Result<bool, String> {
    let mut child = Command::new("unrar")
        .args(["t", "-idq", "-p"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            format!("could not start unrar while validating a RAR password: {error}")
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(error) = stdin
            .write_all(password.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "could not send password to unrar through stdin: {error}"
            ));
        }
    }
    let output = wait_with_timeout(child, "unrar validator")?;
    Ok(output.status.success())
}

fn detect_7z(path: &Path) -> Result<FileFormat, FileSearchError> {
    use sevenz_rust::{Password, SevenZReader};

    let mut archive = match SevenZReader::open(path, Password::empty()) {
        Ok(archive) => archive,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            return Ok(FileFormat::SevenZip);
        }
        Err(error) => {
            return Err(FileSearchError::Invalid(format!(
                "could not inspect 7z archive with the native validator: {error}"
            )));
        }
    };
    match archive.for_each_entries(|_, reader| {
        std::io::copy(reader, &mut std::io::sink())
            .map_err(|error| sevenz_rust::Error::other(error.to_string()))?;
        Ok(true)
    }) {
        Ok(()) => Err(FileSearchError::Invalid(
            "7z archive is not encrypted; no password recovery is necessary".into(),
        )),
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            Ok(FileFormat::SevenZip)
        }
        Err(error) => Err(FileSearchError::Invalid(format!(
            "could not validate 7z encryption metadata: {error}"
        ))),
    }
}

fn ensure_tool(program: &str, args: &[&str], message: &str) -> Result<(), FileSearchError> {
    let available = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(available, Ok(status) if status.success()) {
        Ok(())
    } else {
        Err(FileSearchError::Invalid(message.into()))
    }
}

fn ensure_office_backend(path: &Path) -> Result<(), FileSearchError> {
    let script = "import msoffcrypto";
    let available = Command::new("python3")
        .arg("-c")
        .arg(script)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !matches!(available, Ok(status) if status.success()) {
        return Err(FileSearchError::Invalid("encrypted Office files require the optional Python package msoffcrypto-tool (install it in the Python environment used by cravdata)".into()));
    }
    let script = "import sys,msoffcrypto; f=msoffcrypto.OfficeFile(open(sys.argv[1],'rb')); sys.exit(0 if f.is_encrypted() else 3)";
    let is_encrypted = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(is_encrypted, Ok(status) if status.success()) {
        Ok(())
    } else {
        Err(FileSearchError::Invalid(
            "OLE document is not a supported encrypted Office file".into(),
        ))
    }
}

fn verify(path: &Path, format: FileFormat, password: &str) -> Result<bool, String> {
    match format {
        FileFormat::Pdf => verify_pdf(path, password),
        FileFormat::Archive => Ok(verify_archive(path, password)),
        FileFormat::Rar => verify_rar(path, password),
        FileFormat::SevenZip => verify_7z(path, password),
        FileFormat::Office => verify_office(path, password),
    }
}

fn verify_pdf(path: &Path, password: &str) -> Result<bool, String> {
    match QPdf::read_encrypted(path, password) {
        Ok(document) => {
            if document.is_encrypted() {
                Ok(true)
            } else {
                Err("qpdf loaded a PDF that is unexpectedly unencrypted".into())
            }
        }
        Err(error) if error.error_code() == QPdfErrorCode::InvalidPassword => Ok(false),
        Err(error) => Err(format!("qpdf failed while validating the PDF: {error}")),
    }
}

fn verify_archive(path: &Path, password: &str) -> bool {
    let Ok(mut archive) = ReadArchive::open_with_passphrase(path, password) else {
        return false;
    };
    let mut encrypted_entry_seen = archive.has_data_block();
    loop {
        let entry_encrypted = {
            let entry = match archive.next_entry() {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(_) => return false,
            };
            entry.is_encrypted() || entry.is_data_encrypted() || entry.is_metadata_encrypted()
        };
        encrypted_entry_seen |= entry_encrypted || archive.has_data_block();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            match archive.read_data(&mut buffer) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    }
    encrypted_entry_seen || archive.has_data_block()
}

fn verify_7z(path: &Path, password: &str) -> Result<bool, String> {
    use sevenz_rust::{Password, SevenZReader};

    let mut archive = match SevenZReader::open(path, Password::from(password)) {
        Ok(archive) => archive,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            return Ok(false);
        }
        Err(error) => {
            return Err(format!(
                "could not open 7z archive for password validation: {error}"
            ));
        }
    };
    match archive.for_each_entries(|_, reader| {
        std::io::copy(reader, &mut std::io::sink())
            .map_err(|error| sevenz_rust::Error::other(error.to_string()))?;
        Ok(true)
    }) {
        Ok(()) => Ok(true),
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            Ok(false)
        }
        Err(error) => Err(format!("7z validation failed: {error}")),
    }
}

struct OfficeValidatorWorker {
    path: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl OfficeValidatorWorker {
    fn spawn(path: &Path) -> Result<Self, String> {
        const SCRIPT: &str = r#"import sys,tempfile,msoffcrypto,signal
path=sys.argv[1]
def timeout_handler(signum, frame):
 print('E', flush=True)
 sys.exit(124)
signal.signal(signal.SIGALRM, timeout_handler)
for line in sys.stdin:
 password=line.rstrip('\n')
 signal.alarm(120)
 try:
  with open(path,'rb') as source:
   document=msoffcrypto.OfficeFile(source)
   document.load_key(password=password)
   with tempfile.TemporaryFile() as output: document.decrypt(output)
  result='1'
 except Exception:
  result='0'
 finally:
  signal.alarm(0)
 print(result, flush=True)
"#;
        let mut child = Command::new("python3")
            .arg("-u")
            .arg("-c")
            .arg(SCRIPT)
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start the persistent Office validator: {error}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Office validator stdin was not available".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Office validator stdout was not available".to_owned())?;
        Ok(Self {
            path: path.to_path_buf(),
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    fn verify(&mut self, password: &str) -> Result<bool, String> {
        self.stdin
            .write_all(password.as_bytes())
            .and_then(|()| self.stdin.write_all(b"\n"))
            .and_then(|()| self.stdin.flush())
            .map_err(|error| format!("could not send password to the Office worker: {error}"))?;
        let mut response = String::new();
        let count = self
            .stdout
            .read_line(&mut response)
            .map_err(|error| format!("could not read Office worker response: {error}"))?;
        if count == 0 {
            let status = self.child.try_wait().ok().flatten();
            return Err(format!(
                "Office validator exited before returning a result (status: {status:?}); the 120-second per-candidate timeout may have expired"
            ));
        }
        match response.trim() {
            "1" => Ok(true),
            "0" => Ok(false),
            "E" => Err("Office validator exceeded the 120-second per-candidate timeout".into()),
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

fn verify_office(path: &Path, password: &str) -> Result<bool, String> {
    OFFICE_VALIDATOR.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|worker| worker.path != path) {
            *slot = Some(OfficeValidatorWorker::spawn(path)?);
        }
        slot.as_mut()
            .expect("Office worker was initialized")
            .verify(password)
    })
}

const VALIDATOR_TIMEOUT: Duration = Duration::from_secs(120);

fn wait_with_timeout(child: Child, backend: &str) -> Result<Output, String> {
    wait_with_timeout_for(child, backend, VALIDATOR_TIMEOUT)
}

fn wait_with_timeout_for(
    mut child: Child,
    backend: &str,
    timeout: Duration,
) -> Result<Output, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return child
                    .wait_with_output()
                    .map_err(|error| format!("could not collect {backend} output: {error}"));
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{backend} exceeded the {}-second validation timeout; the search was stopped and its checkpoint was retained",
                    timeout.as_secs_f64()
                ));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("could not monitor {backend}: {error}"));
            }
        }
    }
}

fn remove_checkpoint(path: &Path) {
    let _ = fs::remove_file(path);
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(format!(".tmp.{}", std::process::id()));
    let _ = fs::remove_file(PathBuf::from(temporary));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_pdf_signature() {
        let path = std::env::temp_dir().join(format!("cravdata-empty-{}.pdf", std::process::id()));
        fs::write(&path, b"%PDF-1.7\nnot encrypted").unwrap();
        assert!(
            matches!(detect_format(&path), Err(FileSearchError::Invalid(message)) if message.contains("qpdf could not read"))
        );
        let _ = fs::remove_file(path);
    }
    #[cfg(unix)]
    #[test]
    fn external_validator_timeout_is_reported_and_child_is_stopped() {
        let child = Command::new("sh")
            .args(["-c", "exec sleep 5"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let result = wait_with_timeout_for(child, "test validator", Duration::from_millis(20));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unreadable_archive_signatures_instead_of_returning_no_match() {
        let path = std::env::temp_dir().join(format!(
            "cravdata-invalid-archive-{}.zip",
            std::process::id()
        ));
        fs::write(&path, b"PK\x03\x04this is not a valid archive").unwrap();
        let result = detect_format(&path);
        assert!(
            matches!(result, Err(FileSearchError::Invalid(message)) if message.contains("libarchive") || message.contains("archive"))
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn rejects_empty_file() {
        let path = std::env::temp_dir().join(format!("cravdata-empty-{}.bin", std::process::id()));
        fs::write(&path, []).unwrap();
        let config = FileSearchConfig {
            path: path.to_string_lossy().into_owned(),
            charset: "ab".into(),
            min_len: 1,
            max_len: 2,
            threads: 1,
            checkpoint_path: None,
            quiet: true,
        };
        assert!(search(&config).unwrap_err().to_string().contains("empty"));
        let _ = fs::remove_file(path);
    }
}
