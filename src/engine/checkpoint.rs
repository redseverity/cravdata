use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const VERSION: &str = "CRAVDATA_CHECKPOINT_2";

#[derive(Debug)]
pub enum CheckpointError {
    Io(std::io::Error),
    Invalid,
    Mismatch,
    Busy,
}

pub struct CheckpointLock {
    _file: File,
}
impl CheckpointLock {
    pub fn acquire(checkpoint: &Path) -> Result<Self, CheckpointError> {
        use fs2::FileExt;
        let mut lock_path = checkpoint.as_os_str().to_os_string();
        lock_path.push(".lock");
        let path = PathBuf::from(lock_path);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        file.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                CheckpointError::Busy
            } else {
                CheckpointError::Io(error)
            }
        })?;
        Ok(Self { _file: file })
    }
}
impl Drop for CheckpointLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self._file);
    }
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "checkpoint I/O error: {error}"),
            Self::Invalid => {
                f.write_str("checkpoint is invalid, corrupted, or from an unsupported version")
            }
            Self::Mismatch => {
                f.write_str("checkpoint does not match the target or search configuration")
            }
            Self::Busy => f.write_str("another cravdata process is already using this checkpoint"),
        }
    }
}
impl std::error::Error for CheckpointError {}
impl From<std::io::Error> for CheckpointError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

pub fn save(
    path: &Path,
    kind: &str,
    fingerprint: &str,
    total: u128,
    next: u128,
) -> Result<(), CheckpointError> {
    if next > total {
        return Err(CheckpointError::Invalid);
    }
    let payload = format!(
        "{VERSION}\n{}\n{}\n{total}\n{next}\n",
        hex(kind.as_bytes()),
        hex(fingerprint.as_bytes())
    );
    let data = format!("{payload}{}\n", checksum(payload.as_bytes()));
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(format!(".tmp.{}", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let _ = fs::remove_file(&temporary);
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        let parent = path
            .parent()
            .filter(|value| !value.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if let Ok(directory) = File::open(parent) {
            directory.sync_all()?;
        }
        Ok::<(), std::io::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(CheckpointError::Io)
}

pub fn load(
    path: &Path,
    kind: &str,
    fingerprint: &str,
    total: u128,
) -> Result<u128, CheckpointError> {
    let file = File::open(path)?;
    if file.metadata()?.len() > crate::limits::MAX_CHECKPOINT_BYTES {
        return Err(CheckpointError::Invalid);
    }
    let mut data = String::new();
    file.take(crate::limits::MAX_CHECKPOINT_BYTES + 1)
        .read_to_string(&mut data)?;
    let lines: Vec<&str> = data.lines().collect();
    if lines.len() != 6 || lines[0] != VERSION {
        return Err(CheckpointError::Invalid);
    }
    let payload = format!(
        "{}\n{}\n{}\n{}\n{}\n",
        lines[0], lines[1], lines[2], lines[3], lines[4]
    );
    let stored_checksum = lines[5];
    if checksum(payload.as_bytes()) != stored_checksum {
        return Err(CheckpointError::Invalid);
    }
    let stored_kind = unhex(lines[1])?;
    let stored_fingerprint = unhex(lines[2])?;
    let stored_total = lines[3]
        .parse::<u128>()
        .map_err(|_| CheckpointError::Invalid)?;
    let next = lines[4]
        .parse::<u128>()
        .map_err(|_| CheckpointError::Invalid)?;
    if stored_kind != kind || stored_fingerprint != fingerprint || stored_total != total {
        return Err(CheckpointError::Mismatch);
    }
    if next > total {
        return Err(CheckpointError::Invalid);
    }
    Ok(next)
}

pub(crate) const fn exceeds_input_limit(size_bytes: u64, max_bytes: u64) -> bool {
    max_bytes != 0 && size_bytes > max_bytes
}

pub fn file_fingerprint(path: &Path) -> Result<String, CheckpointError> {
    file_fingerprint_with_limit(path, crate::limits::MAX_INPUT_FILE_BYTES)
}

pub fn file_fingerprint_with_limit(path: &Path, max_bytes: u64) -> Result<String, CheckpointError> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if exceeds_input_limit(metadata.len(), max_bytes) {
        return Err(CheckpointError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "target file exceeds the configured input-size ceiling",
        )));
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            CheckpointError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "target file size overflow",
            ))
        })?;
        if exceeds_input_limit(total, max_bytes) {
            return Err(CheckpointError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "target file grew beyond the configured input-size ceiling",
            )));
        }
        hasher.update(&buffer[..count]);
    }
    if total != metadata.len() || file.metadata()?.len() != total {
        return Err(CheckpointError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "target file changed while its fingerprint was being calculated",
        )));
    }
    Ok(format!("{}:{}", total, to_hex(&hasher.finalize())))
}

fn checksum(bytes: &[u8]) -> String {
    to_hex(&Sha256::digest(bytes))
}
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn unhex(value: &str) -> Result<String, CheckpointError> {
    if value.len() % 2 != 0 {
        return Err(CheckpointError::Invalid);
    }
    let bytes = value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let part = std::str::from_utf8(pair).map_err(|_| CheckpointError::Invalid)?;
            u8::from_str_radix(part, 16).map_err(|_| CheckpointError::Invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    String::from_utf8(bytes).map_err(|_| CheckpointError::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "cravdata-checkpoint-{}-{nonce}.state",
            std::process::id()
        ))
    }
    #[test]
    fn checkpoint_lock_is_exclusive_and_released_on_drop() {
        let path = temp();
        let lock = CheckpointLock::acquire(&path).unwrap();
        assert!(matches!(
            CheckpointLock::acquire(&path),
            Err(CheckpointError::Busy)
        ));
        drop(lock);
        assert!(CheckpointLock::acquire(&path).is_ok());
        let _ = fs::remove_file(format!("{}.lock", path.display()));
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn checkpoint_lock_is_enforced_by_the_operating_system() {
        use std::process::Command;
        let path = temp();
        let lock = CheckpointLock::acquire(&path).unwrap();
        let lock_path = format!("{}.lock", path.display());
        let blocked = Command::new("flock")
            .args(["-n", &lock_path, "true"])
            .status()
            .unwrap();
        assert!(
            !blocked.success(),
            "a second process must not acquire the lock"
        );
        drop(lock);
        let available = Command::new("flock")
            .args(["-n", &lock_path, "true"])
            .status()
            .unwrap();
        assert!(
            available.success(),
            "the OS lock must release after owner exit"
        );
        let mut crashed_owner = Command::new("flock")
            .args(["-F", &lock_path, "sleep", "30"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        crashed_owner.kill().unwrap();
        crashed_owner.wait().unwrap();
        assert!(
            CheckpointLock::acquire(&path).is_ok(),
            "the OS must release a lock when its owner is killed"
        );
        let _ = fs::remove_file(lock_path);
    }

    #[test]
    fn incomplete_temporary_checkpoint_does_not_replace_valid_state() {
        let path = temp();
        save(&path, "hash", "sha256:abc", 100, 40).unwrap();
        let temporary = PathBuf::from(format!("{}.tmp.interrupted", path.display()));
        fs::write(&temporary, b"partial checkpoint").unwrap();
        assert_eq!(load(&path, "hash", "sha256:abc", 100).unwrap(), 40);
        let _ = fs::remove_file(temporary);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn zero_input_limit_means_unlimited() {
        assert!(!exceeds_input_limit(u64::MAX, 0));
        assert!(exceeds_input_limit(
            2 * 1024 * 1024 * 1024 + 1,
            2 * 1024 * 1024 * 1024
        ));
        let path = temp();
        fs::write(&path, b"small file").unwrap();
        assert!(file_fingerprint_with_limit(&path, 0).is_ok());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn file_fingerprint_rejects_files_above_the_input_ceiling() {
        let path = temp();
        let file = File::create(&path).unwrap();
        file.set_len(crate::limits::MAX_INPUT_FILE_BYTES + 1)
            .unwrap();
        assert!(file_fingerprint(&path).is_err());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn file_fingerprint_changes_when_content_changes() {
        let path = temp();
        fs::write(&path, b"first").unwrap();
        let first = file_fingerprint(&path).unwrap();
        fs::write(&path, b"second").unwrap();
        assert_ne!(first, file_fingerprint(&path).unwrap());
        let _ = fs::remove_file(path);
    }
    #[test]
    fn round_trips_and_detects_tampering_and_mismatch() {
        let path = temp();
        save(&path, "hash", "sha256:abc", 100, 50).unwrap();
        assert_eq!(load(&path, "hash", "sha256:abc", 100).unwrap(), 50);
        assert!(matches!(
            load(&path, "file", "sha256:abc", 100),
            Err(CheckpointError::Mismatch)
        ));
        let mut content = fs::read_to_string(&path).unwrap();
        content = content.replace("50\n", "51\n");
        fs::write(&path, content).unwrap();
        assert!(matches!(
            load(&path, "hash", "sha256:abc", 100),
            Err(CheckpointError::Invalid)
        ));
        let _ = fs::remove_file(path);
    }
}
