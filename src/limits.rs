pub const MAX_WORKERS: usize = 64;
pub const MAX_CHARSET_SYMBOLS: usize = 4_096;
pub const MAX_CANDIDATE_LENGTH: usize = 10_000;
pub const MAX_CHECKPOINT_BYTES: u64 = 64 * 1024;
pub const CHECKPOINT_BATCH_SIZE: u128 = 50_000;
pub const PROGRESS_INTERVAL_MS: u128 = 250;
