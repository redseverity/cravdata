use std::thread;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub threads: usize,
    pub iteration_limit: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkReport {
    pub keyspace_size: u128,
    pub iterations: u64,
    pub workers: usize,
    pub checksum: u64,
    pub elapsed_nanos: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    EmptyCharset,
    InvalidLengthRange,
    DuplicateCharsetSymbols,
    KeyspaceOverflow,
    WorkerPanicked,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::EmptyCharset => "charset must contain at least one Unicode scalar value",
            Self::InvalidLengthRange => "minimum length must be nonzero and <= maximum length",
            Self::DuplicateCharsetSymbols => "charset must not contain duplicate Unicode scalar values",
            Self::KeyspaceOverflow => "keyspace cardinality exceeds u128 capacity",
            Self::WorkerPanicked => "a benchmark worker panicked",
        };
        f.write_str(message)
    }
}

impl std::error::Error for EngineError {}

pub fn keyspace_size(charset_len: usize, min_len: usize, max_len: usize) -> Result<u128, EngineError> {
    if charset_len == 0 {
        return Err(EngineError::EmptyCharset);
    }
    if min_len == 0 || min_len > max_len {
        return Err(EngineError::InvalidLengthRange);
    }
    let base = charset_len as u128;
    let mut power = 1_u128;
    let mut total = 0_u128;
    for length in 1..=max_len {
        power = power.checked_mul(base).ok_or(EngineError::KeyspaceOverflow)?;
        if length >= min_len {
            total = total.checked_add(power).ok_or(EngineError::KeyspaceOverflow)?;
        }
    }
    Ok(total)
}

pub fn run_benchmark(config: &EngineConfig) -> Result<BenchmarkReport, EngineError> {
    let symbols: Vec<char> = config.charset.chars().collect();
    if symbols.is_empty() {
        return Err(EngineError::EmptyCharset);
    }
    let mut unique = symbols.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != symbols.len() {
        return Err(EngineError::DuplicateCharsetSymbols);
    }
    let total = keyspace_size(symbols.len(), config.min_len, config.max_len)?;
    let iterations = total.min(u128::from(config.iteration_limit)) as u64;
    let workers = config.threads.max(1).min(iterations.max(1) as usize);
    let started = Instant::now();

    let checksum = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            let start = (u128::from(iterations) * worker as u128) / workers as u128;
            let end = (u128::from(iterations) * (worker + 1) as u128) / workers as u128;
            handles.push(scope.spawn(move || {
                let mut state = 0_u64;
                for index in start..end {
                    state ^= mix64(index as u64);
                }
                state
            }));
        }
        let mut combined = 0_u64;
        for handle in handles {
            combined ^= handle.join().map_err(|_| EngineError::WorkerPanicked)?;
        }
        Ok::<u64, EngineError>(combined)
    })?;

    Ok(BenchmarkReport {
        keyspace_size: total,
        iterations,
        workers,
        checksum,
        elapsed_nanos: started.elapsed().as_nanos(),
    })
}

#[inline]
fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_cartesian_keyspace_cardinality() {
        assert_eq!(keyspace_size(2, 1, 3).unwrap(), 14);
        assert_eq!(keyspace_size(10, 2, 2).unwrap(), 100);
    }

    #[test]
    fn rejects_invalid_ranges_and_overflow() {
        assert_eq!(keyspace_size(2, 0, 3), Err(EngineError::InvalidLengthRange));
        assert_eq!(keyspace_size(0, 1, 3), Err(EngineError::EmptyCharset));
        assert_eq!(keyspace_size(256, 1, 100), Err(EngineError::KeyspaceOverflow));
    }

    #[test]
    fn benchmark_is_deterministic_across_worker_counts() {
        let base = EngineConfig { charset: "abc".into(), min_len: 1, max_len: 5, threads: 1, iteration_limit: 10_000 };
        let one = run_benchmark(&base).unwrap();
        let many = run_benchmark(&EngineConfig { threads: 4, ..base }).unwrap();
        assert_eq!(one.keyspace_size, many.keyspace_size);
        assert_eq!(one.iterations, many.iterations);
        assert_eq!(one.checksum, many.checksum);
    }

    #[test]
    fn rejects_duplicate_unicode_symbols() {
        let config = EngineConfig { charset: "aáa".into(), min_len: 1, max_len: 2, threads: 2, iteration_limit: 100 };
        assert_eq!(run_benchmark(&config), Err(EngineError::DuplicateCharsetSymbols));
    }
}

pub mod hash;

pub mod file;
pub mod pdf;
