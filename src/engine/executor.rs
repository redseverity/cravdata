use super::candidate::CandidateSpace;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReport {
    pub found: Option<String>,
    pub tested: u128,
    pub workers: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchError {
    InvalidRange,
    WorkerPanicked,
    CounterOverflow,
    Validator(String),
}
impl std::fmt::Display for BatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRange => f.write_str("invalid candidate batch range"),
            Self::WorkerPanicked => f.write_str("search worker panicked"),
            Self::CounterOverflow => f.write_str("candidate counter overflow"),
            Self::Validator(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for BatchError {}

pub fn execute_batch<F>(
    space: &CandidateSpace,
    start: u128,
    end: u128,
    requested_workers: usize,
    validator: &F,
) -> Result<BatchReport, BatchError>
where
    F: Fn(&str) -> Result<bool, String> + Sync,
{
    if start > end || end > space.size() {
        return Err(BatchError::InvalidRange);
    }
    if start == end {
        return Ok(BatchReport {
            found: None,
            tested: 0,
            workers: 0,
        });
    }
    let workers = requested_workers
        .clamp(1, crate::limits::MAX_WORKERS)
        .min((end - start).min(crate::limits::MAX_WORKERS as u128) as usize)
        .max(1);
    let stop = AtomicBool::new(false);
    let found = Mutex::new(None::<String>);
    let validation_error = Mutex::new(None::<String>);
    let tested = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            let worker_start = start + (end - start) * worker as u128 / workers as u128;
            let worker_end = start + (end - start) * (worker + 1) as u128 / workers as u128;
            let stop_ref = &stop;
            let found_ref = &found;
            let error_ref = &validation_error;
            handles.push(scope.spawn(move || {
                let mut count = 0_u128;
                let mut candidate = String::with_capacity(space.max_len().saturating_mul(4));
                for index in worker_start..worker_end {
                    if stop_ref.load(Ordering::Relaxed) || crate::cancellation::is_requested() {
                        break;
                    }
                    if !space.decode_into(index, &mut candidate) {
                        break;
                    }
                    count += 1;
                    match validator(&candidate) {
                        Ok(true) => {
                            let mut slot =
                                found_ref.lock().unwrap_or_else(|error| error.into_inner());
                            if slot.is_none() {
                                *slot = Some(candidate.clone());
                            }
                            stop_ref.store(true, Ordering::Relaxed);
                            break;
                        }
                        Ok(false) => {}
                        Err(message) => {
                            let mut slot =
                                error_ref.lock().unwrap_or_else(|error| error.into_inner());
                            if slot.is_none() {
                                *slot = Some(message);
                            }
                            stop_ref.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                count
            }));
        }
        let mut total = 0_u128;
        for handle in handles {
            total = total
                .checked_add(handle.join().map_err(|_| BatchError::WorkerPanicked)?)
                .ok_or(BatchError::CounterOverflow)?;
        }
        Ok::<u128, BatchError>(total)
    })?;
    if let Some(message) = validation_error
        .into_inner()
        .unwrap_or_else(|error| error.into_inner())
    {
        return Err(BatchError::Validator(message));
    }
    let found = found
        .into_inner()
        .unwrap_or_else(|error| error.into_inner());
    Ok(BatchReport {
        found,
        tested,
        workers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_deterministic_batches_and_stops_on_match() {
        let space = CandidateSpace::new("abc", 1, 3).unwrap();
        let result =
            execute_batch(&space, 0, space.size(), 3, &|value| Ok(value == "cab")).unwrap();
        assert_eq!(result.found.as_deref(), Some("cab"));
        assert!(result.tested >= 1);
        assert!(result.tested <= space.size());
    }
    #[test]
    fn validates_batch_bounds() {
        let space = CandidateSpace::new("ab", 1, 2).unwrap();
        assert_eq!(
            execute_batch(&space, 0, 7, 1, &|_| Ok(false)),
            Err(BatchError::InvalidRange)
        );
    }
    #[test]
    fn propagates_validator_failures() {
        let space = CandidateSpace::new("ab", 1, 2).unwrap();
        let result = execute_batch(&space, 0, space.size(), 2, &|_| {
            Err("validator unavailable".into())
        });
        assert!(
            matches!(result, Err(BatchError::Validator(message)) if message == "validator unavailable")
        );
    }
}
