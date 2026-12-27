use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Output};
use std::thread;
use std::time::{Duration, Instant};

use super::{candidate::CandidateSpace, checkpoint, executor::execute_batch, progress::Progress};
mod office;
mod rar;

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
    pub resources: crate::config::ResourceLimits,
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
    config
        .resources
        .validate()
        .map_err(FileSearchError::Invalid)?;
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
    if checkpoint::exceeds_input_limit(metadata.len(), config.resources.max_input_file_bytes) {
        return Err(FileSearchError::Invalid(format!(
            "target file exceeds the {}-byte input limit",
            config.resources.max_input_file_bytes
        )));
    }
    let fingerprint =
        checkpoint::file_fingerprint_with_limit(&path, config.resources.max_input_file_bytes)
            .map_err(|error| FileSearchError::Checkpoint(error.to_string()))?;
    let format = detect_format(&path, &config.resources)?;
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
    let workers = effective_workers(
        config.threads,
        space.size(),
        config.resources.memory_budget_mib,
    );
    let mut worker_resources = config.resources.clone();
    worker_resources.memory_budget_mib = (config.resources.memory_budget_mib / workers)
        .max(crate::limits::FILE_WORKER_MEMORY_ESTIMATE_MIB);
    let started = Instant::now();
    let mut progress = Progress::new(config.quiet, next);
    let mut found = None;
    let mut tested_this_run = 0_u128;

    while next < space.size() {
        let end = next
            .saturating_add(crate::limits::CHECKPOINT_BATCH_SIZE)
            .min(space.size());
        let batch = execute_batch(&space, next, end, workers, &|candidate| {
            verify(&path, format, candidate, &worker_resources)
        })
        .map_err(|error| match error {
            super::executor::BatchError::Validator(message) => FileSearchError::Invalid(message),
            other => FileSearchError::Worker(other.to_string()),
        })?;
        tested_this_run = tested_this_run
            .checked_add(batch.tested)
            .ok_or(FileSearchError::Overflow)?;
        if crate::cancellation::is_requested() {
            if let Some(path) = checkpoint_path.as_deref() {
                checkpoint::save(
                    path,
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
            let message = if checkpoint_path.is_some() {
                "operation interrupted; the active batch will be retried from the saved checkpoint"
            } else {
                "operation interrupted; no checkpoint was configured, so a new run starts from the beginning"
            };
            return Err(FileSearchError::Worker(message.into()));
        }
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
    let final_fingerprint =
        checkpoint::file_fingerprint_with_limit(&path, config.resources.max_input_file_bytes)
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

fn effective_workers(requested: usize, keyspace: u128, memory_budget_mib: usize) -> usize {
    let memory_limited =
        (memory_budget_mib / crate::limits::FILE_WORKER_MEMORY_ESTIMATE_MIB).max(1);
    requested
        .clamp(1, crate::limits::MAX_WORKERS)
        .min(memory_limited)
        .min(keyspace.min(crate::limits::CHECKPOINT_BATCH_SIZE) as usize)
        .max(1)
}

pub fn benchmark_validator(
    path: &Path,
    password: &str,
    iterations: usize,
    resources: &crate::config::ResourceLimits,
) -> Result<(FileFormat, u128), String> {
    resources.validate()?;
    let path = fs::canonicalize(path)
        .map_err(|error| format!("could not resolve benchmark fixture: {error}"))?;
    let metadata = fs::metadata(&path).map_err(|error| error.to_string())?;
    if !metadata.is_file()
        || checkpoint::exceeds_input_limit(metadata.len(), resources.max_input_file_bytes)
    {
        return Err(
            "benchmark fixture is not a regular file or exceeds the configured input limit".into(),
        );
    }
    let format = detect_format(&path, resources).map_err(|error| error.to_string())?;
    let iterations = iterations.max(1);
    let started = Instant::now();
    for _ in 0..iterations {
        if !verify(&path, format, password, resources)? {
            return Err("benchmark password did not validate against the fixture".into());
        }
    }
    Ok((format, started.elapsed().as_nanos()))
}

#[cfg(test)]
fn check_entry_budget(
    entries: &mut u64,
    total: &mut u64,
    size: u64,
    limits: &crate::config::ResourceLimits,
) -> Result<(), String> {
    *entries = entries
        .checked_add(1)
        .ok_or_else(|| "archive entry count overflow".to_owned())?;
    *total = total
        .checked_add(size)
        .ok_or_else(|| "archive uncompressed size overflow".to_owned())?;
    if *entries > limits.max_archive_entries {
        return Err(format!(
            "archive exceeds the {}-entry limit",
            limits.max_archive_entries
        ));
    }
    if size > limits.max_entry_uncompressed_bytes {
        return Err(format!(
            "archive entry exceeds the {}-byte uncompressed size limit",
            limits.max_entry_uncompressed_bytes
        ));
    }
    if *total > limits.max_total_uncompressed_bytes {
        return Err(format!(
            "archive exceeds the {}-byte total uncompressed size limit",
            limits.max_total_uncompressed_bytes
        ));
    }
    Ok(())
}

fn detect_format(
    path: &Path,
    limits: &crate::config::ResourceLimits,
) -> Result<FileFormat, FileSearchError> {
    let mut file = File::open(path).map_err(FileSearchError::Io)?;
    let mut signature = [0_u8; 8];
    let count = file.read(&mut signature).map_err(FileSearchError::Io)?;
    if has_pdf_signature(&signature, count) {
        match crate::worker::inspect_pdf(path, limits) {
            Ok(true) => return Ok(FileFormat::Pdf),
            Ok(false) => {
                return Err(FileSearchError::Invalid(
                    "PDF is not encrypted; no password recovery is necessary".into(),
                ));
            }
            Err(error) => return Err(FileSearchError::Invalid(error)),
        }
    }
    if count >= 6 && &signature[..6] == b"7z\xBC\xAF'\x1C" {
        return match crate::worker::inspect_7z(path, limits) {
            Ok(true) => Ok(FileFormat::SevenZip),
            Ok(false) => Err(FileSearchError::Invalid(
                "7z archive is not encrypted; no password recovery is necessary".into(),
            )),
            Err(error) => Err(FileSearchError::Invalid(error)),
        };
    }
    if count >= 7
        && (&signature[..7] == b"Rar!\x1A\x07\x00" || &signature[..7] == b"Rar!\x1A\x07\x01")
    {
        return rar::detect(path, limits);
    }
    if count == 8 && signature == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        office::ensure_backend(path, limits)?;
        return Ok(FileFormat::Office);
    }
    let known_archive = is_known_archive_signature(path)?;
    match crate::worker::inspect_archive(path, limits) {
        Ok(true) => Ok(FileFormat::Archive),
        Ok(false) if known_archive => Err(FileSearchError::Invalid(
            "archive is not encrypted; no password recovery is necessary".into(),
        )),
        Ok(false) => Err(FileSearchError::Invalid(
            "file format is not recognized as a supported encrypted archive".into(),
        )),
        Err(error) if known_archive => Err(FileSearchError::Invalid(format!(
            "recognized archive could not be validated by the isolated libarchive backend: {error}"
        ))),
        Err(_) => Err(FileSearchError::Invalid(
            "unsupported file format; no validator is available for this file type".into(),
        )),
    }
}

fn has_pdf_signature(signature: &[u8], count: usize) -> bool {
    count >= 5 && signature.get(..5) == Some(b"%PDF-".as_slice())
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

fn verify(
    path: &Path,
    format: FileFormat,
    password: &str,
    limits: &crate::config::ResourceLimits,
) -> Result<bool, String> {
    match format {
        FileFormat::Pdf => crate::worker::verify_pdf(path, password, limits),
        FileFormat::Archive => crate::worker::verify_archive(path, password, limits),
        FileFormat::Rar => rar::verify(path, password, limits),
        FileFormat::SevenZip => crate::worker::verify_7z(path, password, limits),
        FileFormat::Office => office::verify(path, password, limits),
    }
}

pub(super) fn wait_with_timeout_for(
    mut child: Child,
    backend: &str,
    timeout: Duration,
) -> Result<Output, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if crate::cancellation::is_requested() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{backend} was stopped because the operation was interrupted"
            ));
        }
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
    use std::process::{Command, Stdio};
    #[test]
    fn file_worker_concurrency_respects_the_aggregate_memory_budget() {
        assert_eq!(effective_workers(16, 10_000, 64), 1);
        assert_eq!(effective_workers(16, 10_000, 256), 2);
        assert_eq!(effective_workers(16, 2, 256), 2);
    }

    #[test]
    fn archive_budget_rejects_entry_and_aggregate_expansion() {
        let mut entries = 0;
        let mut total = 0;
        for _ in 0..4 {
            assert!(
                check_entry_budget(
                    &mut entries,
                    &mut total,
                    crate::limits::MAX_ENTRY_UNCOMPRESSED_BYTES,
                    &crate::config::ResourceLimits::default()
                )
                .is_ok()
            );
        }
        assert!(
            check_entry_budget(
                &mut entries,
                &mut total,
                1,
                &crate::config::ResourceLimits::default()
            )
            .is_err()
        );
    }

    #[test]
    fn recognizes_pdf_signature() {
        assert!(has_pdf_signature(b"%PDF-1.7", 8));
        assert!(!has_pdf_signature(b"PK\x03\x04", 4));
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
        let result = detect_format(&path, &crate::config::ResourceLimits::default());
        assert!(
            matches!(result, Err(FileSearchError::Invalid(message)) if message.contains("libarchive") || message.contains("archive"))
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn configured_input_file_ceiling_is_enforced() {
        let path =
            std::env::temp_dir().join(format!("cravdata-size-limit-{}.bin", std::process::id()));
        let file = File::create(&path).unwrap();
        file.set_len(2 * 1024 * 1024).unwrap();
        let resources = crate::config::ResourceLimits {
            max_input_file_bytes: 1024 * 1024,
            ..crate::config::ResourceLimits::default()
        };
        let config = FileSearchConfig {
            path: path.to_string_lossy().into_owned(),
            charset: "ab".into(),
            min_len: 1,
            max_len: 2,
            threads: 1,
            checkpoint_path: None,
            quiet: true,
            resources,
        };
        assert!(
            search(&config)
                .unwrap_err()
                .to_string()
                .contains("input limit")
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
            resources: crate::config::ResourceLimits::default(),
        };
        assert!(search(&config).unwrap_err().to_string().contains("empty"));
        let _ = fs::remove_file(path);
    }
}
