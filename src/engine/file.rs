use libarchive2::ReadArchive;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use std::thread;
use std::time::Instant;

const CHECKPOINT_BATCH: u128 = 50_000;

#[derive(Debug, Clone)]
pub struct FileSearchConfig {
    pub path: String,
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub threads: usize,
    pub checkpoint_path: Option<String>,
}

#[derive(Debug)]
pub struct FileSearchReport {
    pub found: Option<String>,
    pub tested: u128,
    pub keyspace: u128,
    pub elapsed_nanos: u128,
    pub workers: usize,
    pub resumed_from: u128,
}

#[derive(Debug)]
pub enum FileSearchError {
    Invalid(String),
    Overflow,
    WorkerPanicked,
    Io(String),
    CheckpointFormat,
    CheckpointMismatch,
}

impl std::fmt::Display for FileSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(s) | Self::Io(s) => f.write_str(s),
            Self::Overflow => f.write_str("keyspace exceeds u128 capacity"),
            Self::WorkerPanicked => f.write_str("file-search worker panicked"),
            Self::CheckpointFormat => f.write_str("checkpoint file is invalid or corrupted"),
            Self::CheckpointMismatch => f.write_str("checkpoint does not match this archive, charset or length range"),
        }
    }
}
impl std::error::Error for FileSearchError {}

pub fn search(c: &FileSearchConfig) -> Result<FileSearchReport, FileSearchError> {
    let path = PathBuf::from(&c.path);
    if !path.is_file() {
        return Err(FileSearchError::Invalid(format!("target file does not exist or is not a regular file: {}", c.path)));
    }
    let chars: Vec<char> = c.charset.chars().collect();
    if chars.is_empty() || c.min_len == 0 || c.min_len > c.max_len {
        return Err(FileSearchError::Invalid("invalid charset or length range".into()));
    }
    let mut unique = chars.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != chars.len() {
        return Err(FileSearchError::Invalid("charset contains duplicate symbols".into()));
    }

    let mut keyspace = 0u128;
    let mut power = 1u128;
    for len in 1..=c.max_len {
        power = power.checked_mul(chars.len() as u128).ok_or(FileSearchError::Overflow)?;
        if len >= c.min_len {
            keyspace = keyspace.checked_add(power).ok_or(FileSearchError::Overflow)?;
        }
    }

    let checkpoint = c.checkpoint_path.as_deref().map(PathBuf::from);
    if let Some(cp) = checkpoint.as_deref() {
        if cp.exists() && fs::canonicalize(cp).ok() == fs::canonicalize(&path).ok() {
            return Err(FileSearchError::Invalid("checkpoint path must not point to the archive itself".into()));
        }
    }
    let mut next = if let Some(cp) = checkpoint.as_deref() {
        if cp.exists() { load_checkpoint(cp, c, keyspace)? } else { 0 }
    } else { 0 };
    if next > keyspace { return Err(FileSearchError::CheckpointFormat); }
    let resumed_from = next;
    let workers = c.threads.max(1).min(256);
    let started = Instant::now();
    let mut found_result = None;
    let mut tested_this_run = 0u128;

    while next < keyspace {
        let end = if checkpoint.is_some() { next.saturating_add(CHECKPOINT_BATCH).min(keyspace) } else { keyspace };
        let stop = AtomicBool::new(false);
        let found = Mutex::new(None::<String>);
        let batch_workers = workers.min((end - next).min(256) as usize).max(1);
        let batch_tested = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(batch_workers);
            for worker in 0..batch_workers {
                let start = next + (end - next) * worker as u128 / batch_workers as u128;
                let worker_end = next + (end - next) * (worker + 1) as u128 / batch_workers as u128;
                let chars = &chars;
                let stop = &stop;
                let found = &found;
                let path = &path;
                handles.push(scope.spawn(move || {
                    let mut count = 0u128;
                    for index in start..worker_end {
                        if stop.load(Ordering::Relaxed) { break; }
                        let candidate = decode(index, chars, c.min_len, c.max_len);
                        count += 1;
                        if verifies_archive(path, &candidate) {
                            let mut slot = found.lock().unwrap_or_else(|e| e.into_inner());
                            if slot.is_none() {
                                *slot = Some(candidate);
                                stop.store(true, Ordering::Relaxed);
                            }
                            break;
                        }
                    }
                    count
                }));
            }
            let mut total = 0u128;
            for handle in handles {
                total = total.checked_add(handle.join().map_err(|_| FileSearchError::WorkerPanicked)?)
                    .ok_or(FileSearchError::Overflow)?;
            }
            Ok::<u128, FileSearchError>(total)
        })?;
        tested_this_run = tested_this_run.checked_add(batch_tested).ok_or(FileSearchError::Overflow)?;
        found_result = found.into_inner().unwrap_or_else(|e| e.into_inner());
        if found_result.is_some() { break; }
        next = end;
        if let Some(cp) = checkpoint.as_deref() { save_checkpoint(cp, c, keyspace, next)?; }
    }

    let tested = resumed_from.checked_add(tested_this_run).ok_or(FileSearchError::Overflow)?;
    if let Some(cp) = checkpoint.as_deref() {
        if found_result.is_some() || next >= keyspace { remove_checkpoint(cp); }
        else { save_checkpoint(cp, c, keyspace, next)?; }
    }
    Ok(FileSearchReport {
        found: found_result,
        tested,
        keyspace,
        elapsed_nanos: started.elapsed().as_nanos(),
        workers,
        resumed_from,
    })
}

fn verifies_archive(path: &Path, password: &str) -> bool {
    let Ok(mut archive) = ReadArchive::open_with_passphrase(path, password) else { return false; };
    let mut encrypted_entry_seen = false;
    loop {
        let entry = match archive.next_entry() {
            Ok(Some(entry)) => entry,
            Ok(None) => break,
            Err(_) => return false,
        };
        encrypted_entry_seen |= entry.is_data_encrypted() || entry.is_metadata_encrypted();
        drop(entry);
        let mut buffer = [0u8; 8192];
        loop {
            match archive.read_data(&mut buffer) {
                Ok(0) => break,
                Ok(_) => {},
                Err(_) => return false,
            }
        }
    }
    encrypted_entry_seen
}

fn checkpoint_contents(c: &FileSearchConfig, total: u128, next: u128) -> String {
    format!("CRAVDATA_FILE_CHECKPOINT_1\n{total}\n{next}\n{}\n{}\n{}\n{}\n",
        hex_encode(c.path.as_bytes()), hex_encode(c.charset.as_bytes()), c.min_len, c.max_len)
}
fn save_checkpoint(path: &Path, c: &FileSearchConfig, total: u128, next: u128) -> Result<(), FileSearchError> {
    let mut tmp = path.as_os_str().to_os_string(); tmp.push(".tmp"); let tmp = PathBuf::from(tmp);
    let data = checkpoint_contents(c, total, next);
    let mut file = OpenOptions::new().create(true).truncate(true).write(true).open(&tmp).map_err(io_error)?;
    file.write_all(data.as_bytes()).map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    fs::rename(&tmp, path).map_err(io_error)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(dir) = File::open(parent) { let _ = dir.sync_all(); }
    }
    Ok(())
}
fn load_checkpoint(path: &Path, c: &FileSearchConfig, total: u128) -> Result<u128, FileSearchError> {
    let mut data = String::new();
    File::open(path).map_err(io_error)?.read_to_string(&mut data).map_err(io_error)?;
    let lines: Vec<&str> = data.lines().collect();
    if lines.len() != 7 || lines[0] != "CRAVDATA_FILE_CHECKPOINT_1" { return Err(FileSearchError::CheckpointFormat); }
    let stored_total = lines[1].parse::<u128>().map_err(|_| FileSearchError::CheckpointFormat)?;
    let next = lines[2].parse::<u128>().map_err(|_| FileSearchError::CheckpointFormat)?;
    let target = hex_decode(lines[3])?;
    let charset = hex_decode(lines[4])?;
    let min = lines[5].parse::<usize>().map_err(|_| FileSearchError::CheckpointFormat)?;
    let max = lines[6].parse::<usize>().map_err(|_| FileSearchError::CheckpointFormat)?;
    if stored_total != total || target != c.path || charset != c.charset || min != c.min_len || max != c.max_len {
        return Err(FileSearchError::CheckpointMismatch);
    }
    if next > total { return Err(FileSearchError::CheckpointFormat); }
    Ok(next)
}
fn remove_checkpoint(path: &Path) {
    let _ = fs::remove_file(path);
    let mut tmp = path.as_os_str().to_os_string(); tmp.push(".tmp"); let _ = fs::remove_file(PathBuf::from(tmp));
}
fn io_error(e: std::io::Error) -> FileSearchError { FileSearchError::Io(format!("checkpoint I/O error: {e}")) }
fn hex_encode(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
fn hex_decode(value: &str) -> Result<String, FileSearchError> {
    if value.len() % 2 != 0 { return Err(FileSearchError::CheckpointFormat); }
    let mut bytes = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().chunks_exact(2) {
        let s = std::str::from_utf8(pair).map_err(|_| FileSearchError::CheckpointFormat)?;
        bytes.push(u8::from_str_radix(s, 16).map_err(|_| FileSearchError::CheckpointFormat)?);
    }
    String::from_utf8(bytes).map_err(|_| FileSearchError::CheckpointFormat)
}

fn decode(mut index: u128, chars: &[char], min: usize, max: usize) -> String {
    let base = chars.len() as u128;
    let mut len = min;
    loop {
        let count = base.pow(len as u32);
        if index < count { break; }
        index -= count;
        len += 1;
        if len > max { return String::new(); }
    }
    let mut out = vec![chars[0]; len];
    for pos in (0..len).rev() {
        out[pos] = chars[(index % base) as usize];
        index /= base;
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyspace_and_candidate_order_are_deterministic() {
        assert_eq!(decode(0, &['a', 'b'], 1, 2), "a");
        assert_eq!(decode(1, &['a', 'b'], 1, 2), "b");
        assert_eq!(decode(2, &['a', 'b'], 1, 2), "aa");
        assert_eq!(decode(5, &['a', 'b'], 1, 2), "bb");
    }

    #[test]
    fn file_checkpoint_round_trips_and_checks_parameters() {
        let path = std::env::temp_dir().join(format!("cravdata-file-{}.state", std::process::id()));
        let config = FileSearchConfig { path: "archive.zip".into(), charset: "ab".into(), min_len: 1, max_len: 3, threads: 2, checkpoint_path: Some(path.to_string_lossy().into_owned()) };
        save_checkpoint(&path, &config, 14, 5).unwrap();
        assert_eq!(load_checkpoint(&path, &config, 14).unwrap(), 5);
        let changed = FileSearchConfig { charset: "xyz".into(), ..config.clone() };
        assert!(matches!(load_checkpoint(&path, &changed, 14), Err(FileSearchError::CheckpointMismatch)));
        remove_checkpoint(&path);
    }
}
