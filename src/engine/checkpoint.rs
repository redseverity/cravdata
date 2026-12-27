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
    path: PathBuf,
    _file: File,
}
impl CheckpointLock {
    pub fn acquire(checkpoint: &Path) -> Result<Self, CheckpointError> {
        let mut lock_path = checkpoint.as_os_str().to_os_string();
        lock_path.push(".lock");
        let path = PathBuf::from(lock_path);
        let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let mut owner = String::new();
                if File::open(&path)
                    .and_then(|mut file| file.read_to_string(&mut owner))
                    .is_ok()
                {
                    if let Ok(pid) = owner.trim().parse::<u32>() {
                        #[cfg(target_os = "linux")]
                        let alive = Path::new("/proc").join(pid.to_string()).exists();
                        #[cfg(not(target_os = "linux"))]
                        let alive = true;
                        if !alive && fs::remove_file(&path).is_ok() {
                            return Self::acquire(checkpoint);
                        }
                    }
                }
                return Err(CheckpointError::Busy);
            }
            Err(error) => return Err(CheckpointError::Io(error)),
        };
        let mut file = file;
        if let Err(error) = writeln!(file, "{}", std::process::id()).and_then(|()| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(CheckpointError::Io(error));
        }
        Ok(Self { path, _file: file })
    }
}
impl Drop for CheckpointLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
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

pub fn file_fingerprint(path: &Path) -> Result<String, CheckpointError> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{}:{}", metadata.len(), to_hex(&hasher.finalize())))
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
