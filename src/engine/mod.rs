use std::thread;
use std::time::Instant;

pub mod candidate;
pub mod checkpoint;
pub mod executor;
pub mod file;
pub mod hash;
pub mod progress;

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
    Invalid(String),
    WorkerPanicked,
}
impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(value) => f.write_str(value),
            Self::WorkerPanicked => f.write_str("a benchmark worker panicked"),
        }
    }
}
impl std::error::Error for EngineError {}

pub fn run_benchmark(config: &EngineConfig) -> Result<BenchmarkReport, EngineError> {
    let space = candidate::CandidateSpace::new(&config.charset, config.min_len, config.max_len)
        .map_err(|error| EngineError::Invalid(error.to_string()))?;
    let iterations = space.size().min(u128::from(config.iteration_limit)) as u64;
    let workers = config
        .threads
        .clamp(1, crate::limits::MAX_WORKERS)
        .min(iterations.min(crate::limits::MAX_WORKERS as u64).max(1) as usize);
    let started = Instant::now();
    let checksum = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            let start = u128::from(iterations) * worker as u128 / workers as u128;
            let end = u128::from(iterations) * (worker + 1) as u128 / workers as u128;
            handles.push(scope.spawn(move || {
                (start..end)
                    .take_while(|_| !crate::cancellation::is_requested())
                    .fold(0_u64, |state, index| state ^ mix64(index as u64))
            }));
        }
        handles.into_iter().try_fold(0_u64, |combined, handle| {
            handle
                .join()
                .map(|value| combined ^ value)
                .map_err(|_| EngineError::WorkerPanicked)
        })
    })?;
    if crate::cancellation::is_requested() {
        return Err(EngineError::Invalid(
            "operation interrupted by the user".into(),
        ));
    }
    Ok(BenchmarkReport {
        keyspace_size: space.size(),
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
    fn benchmark_is_deterministic_across_worker_counts() {
        let base = EngineConfig {
            charset: "abc".into(),
            min_len: 1,
            max_len: 5,
            threads: 1,
            iteration_limit: 10_000,
        };
        let one = run_benchmark(&base).unwrap();
        let many = run_benchmark(&EngineConfig { threads: 4, ..base }).unwrap();
        assert_eq!(one.keyspace_size, many.keyspace_size);
        assert_eq!(one.iterations, many.iterations);
        assert_eq!(one.checksum, many.checksum);
    }
}
