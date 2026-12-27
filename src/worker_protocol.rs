use libarchive2::ReadArchive;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

fn within_budget(
    entries: &mut u64,
    total: &mut u64,
    size: u64,
    max_entries: u64,
    max_entry: u64,
    max_total: u64,
) -> bool {
    let Some(next_entries) = entries.checked_add(1) else {
        return false;
    };
    let Some(next_total) = total.checked_add(size) else {
        return false;
    };
    if next_entries > max_entries || size > max_entry || next_total > max_total {
        return false;
    }
    *entries = next_entries;
    *total = next_total;
    true
}

fn inspect_archive(path: &Path, max_entries: u64, max_entry: u64, max_total: u64) -> u8 {
    let Ok(mut archive) = ReadArchive::open(path) else {
        return 2;
    };
    let mut encrypted = archive.has_data_block();
    let mut entries = 0;
    let mut total = 0;
    loop {
        let entry_encrypted = {
            let entry = match archive.next_entry() {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(_) => return 2,
            };
            let size = entry.size().max(0) as u64;
            if !within_budget(
                &mut entries,
                &mut total,
                size,
                max_entries,
                max_entry,
                max_total,
            ) {
                return 2;
            }
            entry.is_encrypted() || entry.is_data_encrypted() || entry.is_metadata_encrypted()
        };
        encrypted |= entry_encrypted || archive.has_data_block();
        if encrypted {
            break;
        }
        if archive.skip_data().is_err() {
            return 2;
        }
    }
    if entries == 0 {
        return 2;
    }
    u8::from(encrypted)
}

fn verify_archive(
    path: &Path,
    password: &str,
    max_entries: u64,
    max_entry: u64,
    max_total: u64,
    timeout: Duration,
) -> u8 {
    let Ok(mut archive) = ReadArchive::open_with_passphrase(path, password) else {
        return 0;
    };
    let deadline = Instant::now() + timeout;
    let mut encrypted = archive.has_data_block();
    let mut entries = 0;
    let mut metadata_total = 0;
    let mut actual_total = 0_u64;
    loop {
        if Instant::now() >= deadline {
            return 2;
        }
        let entry_encrypted = {
            let entry = match archive.next_entry() {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(_) => return 0,
            };
            let size = entry.size().max(0) as u64;
            if !within_budget(
                &mut entries,
                &mut metadata_total,
                size,
                max_entries,
                max_entry,
                max_total,
            ) {
                return 2;
            }
            entry.is_encrypted() || entry.is_data_encrypted() || entry.is_metadata_encrypted()
        };
        encrypted |= entry_encrypted || archive.has_data_block();
        let mut entry_total = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            if Instant::now() >= deadline {
                return 2;
            }
            match archive.read_data(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    entry_total = entry_total.saturating_add(count as u64);
                    actual_total = actual_total.saturating_add(count as u64);
                    if entry_total > max_entry || actual_total > max_total {
                        return 2;
                    }
                }
                Err(_) => return 0,
            }
        }
    }
    u8::from(encrypted || archive.has_data_block())
}

fn check_7z_budget<R: Read + std::io::Seek>(
    archive: &sevenz_rust::SevenZReader<R>,
    max_entries: u64,
    max_entry: u64,
    max_total: u64,
) -> bool {
    let mut entries = 0;
    let mut total = 0;
    for entry in archive.archive().files.iter() {
        if !within_budget(
            &mut entries,
            &mut total,
            entry.size(),
            max_entries,
            max_entry,
            max_total,
        ) {
            return false;
        }
    }
    true
}

fn inspect_7z(
    path: &Path,
    max_entries: u64,
    max_entry: u64,
    max_total: u64,
    timeout: Duration,
) -> u8 {
    use sevenz_rust::{Password, SevenZReader};
    let mut archive = match SevenZReader::open(path, Password::empty()) {
        Ok(archive) => archive,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            return 1;
        }
        Err(_) => return 2,
    };
    if !check_7z_budget(&archive, max_entries, max_entry, max_total) {
        return 2;
    }
    let deadline = Instant::now() + timeout;
    let mut total = 0_u64;
    match archive.for_each_entries(|entry, reader| {
        let mut entry_total = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            if Instant::now() >= deadline {
                return Err(sevenz_rust::Error::other("7z inspection timeout"));
            }
            let count = reader.read(&mut buffer).map_err(sevenz_rust::Error::io)?;
            if count == 0 {
                break;
            }
            entry_total = entry_total.saturating_add(count as u64);
            total = total.saturating_add(count as u64);
            if entry_total > max_entry || total > max_total || entry_total > entry.size() {
                return Err(sevenz_rust::Error::other("7z expansion budget exceeded"));
            }
        }
        Ok(true)
    }) {
        Ok(()) => 0,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => 1,
        Err(_) => 2,
    }
}

fn verify_7z(
    path: &Path,
    password: &str,
    max_entries: u64,
    max_entry: u64,
    max_total: u64,
    timeout: Duration,
) -> u8 {
    use sevenz_rust::{Password, SevenZReader};
    let mut archive = match SevenZReader::open(path, Password::from(password)) {
        Ok(archive) => archive,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => {
            return 0;
        }
        Err(_) => return 2,
    };
    if !check_7z_budget(&archive, max_entries, max_entry, max_total) {
        return 2;
    }
    let deadline = Instant::now() + timeout;
    let mut total = 0_u64;
    match archive.for_each_entries(|entry, reader| {
        let mut entry_total = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            if Instant::now() >= deadline {
                return Err(sevenz_rust::Error::other("7z validation timeout"));
            }
            let count = reader.read(&mut buffer).map_err(sevenz_rust::Error::io)?;
            if count == 0 {
                break;
            }
            entry_total = entry_total.saturating_add(count as u64);
            total = total.saturating_add(count as u64);
            if entry_total > max_entry || total > max_total || entry_total > entry.size() {
                return Err(sevenz_rust::Error::other("7z expansion budget exceeded"));
            }
        }
        Ok(true)
    }) {
        Ok(()) => 1,
        Err(sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)) => 0,
        Err(_) => 2,
    }
}

pub fn run() -> std::process::ExitCode {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    loop {
        let mut header = [0_u8; 41];
        match input.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                return std::process::ExitCode::SUCCESS;
            }
            Err(_) => std::process::exit(2),
        }
        let operation = header[0];
        let path_len = u32::from_le_bytes(header[1..5].try_into().expect("fixed header")) as usize;
        let password_len =
            u32::from_le_bytes(header[5..9].try_into().expect("fixed header")) as usize;
        let max_entries = u64::from_le_bytes(header[9..17].try_into().expect("fixed header"));
        let max_entry = u64::from_le_bytes(header[17..25].try_into().expect("fixed header"));
        let max_total = u64::from_le_bytes(header[25..33].try_into().expect("fixed header"));
        let timeout_secs = u64::from_le_bytes(header[33..41].try_into().expect("fixed header"));
        if path_len == 0 || path_len > 32_768 || password_len > 65_536 || operation > 5 {
            std::process::exit(2);
        }
        let mut path = vec![0_u8; path_len];
        let mut password = vec![0_u8; password_len];
        if input.read_exact(&mut path).is_err() || input.read_exact(&mut password).is_err() {
            std::process::exit(2);
        }
        let Ok(path) = String::from_utf8(path) else {
            std::process::exit(2)
        };
        let password = String::from_utf8_lossy(&password);
        let timeout = Duration::from_secs(timeout_secs);
        let result = match operation {
            0 => match qpdf::QPdf::read(Path::new(&path)) {
                Ok(document) if document.is_encrypted() => 1,
                Ok(_) => 0,
                Err(error) if error.error_code() == qpdf::QPdfErrorCode::InvalidPassword => 1,
                Err(_) => 2,
            },
            1 => match qpdf::QPdf::read_encrypted(Path::new(&path), &password) {
                Ok(document) if document.is_encrypted() => 1,
                Ok(_) => 2,
                Err(error) if error.error_code() == qpdf::QPdfErrorCode::InvalidPassword => 0,
                Err(_) => 2,
            },
            2 => inspect_archive(Path::new(&path), max_entries, max_entry, max_total),
            3 => verify_archive(
                Path::new(&path),
                &password,
                max_entries,
                max_entry,
                max_total,
                timeout,
            ),
            4 => inspect_7z(Path::new(&path), max_entries, max_entry, max_total, timeout),
            5 => verify_7z(
                Path::new(&path),
                &password,
                max_entries,
                max_entry,
                max_total,
                timeout,
            ),
            _ => 2,
        };
        if output
            .write_all(&[result])
            .and_then(|()| output.flush())
            .is_err()
        {
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::within_budget;

    #[test]
    fn archive_budget_enforces_entry_count_and_expanded_bytes() {
        let mut entries = 0;
        let mut total = 0;
        assert!(within_budget(&mut entries, &mut total, 10, 2, 10, 20));
        assert!(within_budget(&mut entries, &mut total, 10, 2, 10, 20));
        assert!(!within_budget(&mut entries, &mut total, 1, 2, 10, 20));
        let mut entries = 0;
        let mut total = 0;
        assert!(!within_budget(&mut entries, &mut total, 11, 2, 10, 20));
        assert!(within_budget(&mut entries, &mut total, 10, 2, 10, 20));
        assert!(!within_budget(&mut entries, &mut total, 11, 2, 10, 20));
    }
}
