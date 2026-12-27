pub const MAX_WORKERS: usize = 64;
pub const MAX_CHARSET_SYMBOLS: usize = 4_096;
pub const MAX_CANDIDATE_LENGTH: usize = 10_000;
pub const MAX_CHECKPOINT_BYTES: u64 = 64 * 1024;
pub const CHECKPOINT_BATCH_SIZE: u128 = 50_000;
pub const PROGRESS_INTERVAL_MS: u128 = 250;

// Defensive ceilings for untrusted container metadata and decompression.
pub const MAX_INPUT_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: u64 = 100_000;
pub const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const VALIDATOR_TIMEOUT_SECS: u64 = 120;

pub const DEFAULT_MEMORY_BUDGET_MIB: usize = 256;
pub const FILE_WORKER_MEMORY_ESTIMATE_MIB: usize = 128;
