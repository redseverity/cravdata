use password_hash::PasswordHash;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{candidate::CandidateSpace, checkpoint, executor::execute_batch, progress::Progress};
mod verify;
use verify::{decode_hex, digest_length, verify_candidate};

#[derive(Debug, Clone)]
pub struct HashSearchConfig {
    pub algorithm: String,
    pub target: String,
    pub salt: Option<Vec<u8>>,
    pub rounds: Option<u32>,
    pub charset: String,
    pub min_len: usize,
    pub max_len: usize,
    pub threads: usize,
    pub checkpoint_path: Option<String>,
    pub quiet: bool,
    pub memory_budget_mib: usize,
}

#[derive(Debug, Clone)]
pub struct HashSearchReport {
    pub found: Option<String>,
    pub tested: u128,
    pub keyspace: u128,
    pub elapsed_nanos: u128,
    pub workers: usize,
    pub resumed_from: u128,
}

#[derive(Debug)]
pub enum HashSearchError {
    Invalid(String),
    Candidate(String),
    Checkpoint(String),
    Worker(String),
    Overflow,
}
impl std::fmt::Display for HashSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(value)
            | Self::Candidate(value)
            | Self::Checkpoint(value)
            | Self::Worker(value) => f.write_str(value),
            Self::Overflow => f.write_str("search counter exceeds u128 capacity"),
        }
    }
}
impl std::error::Error for HashSearchError {}

pub fn search(config: &HashSearchConfig) -> Result<HashSearchReport, HashSearchError> {
    if !(128..=65_536).contains(&config.memory_budget_mib) {
        return Err(HashSearchError::Invalid(
            "memory budget must be between 128 and 65536 MiB".into(),
        ));
    }
    let space = CandidateSpace::new(&config.charset, config.min_len, config.max_len)
        .map_err(|error| HashSearchError::Candidate(error.to_string()))?;
    let encoded = matches!(config.algorithm.as_str(), "bcrypt" | "scrypt" | "argon2");
    let target = if encoded {
        Vec::new()
    } else {
        decode_hex(&config.target).ok_or_else(|| {
            HashSearchError::Invalid("target digest must be valid hexadecimal".into())
        })?
    };
    let expected_length = digest_length(&config.algorithm);
    let parsed_password_hash = if matches!(config.algorithm.as_str(), "scrypt" | "argon2") {
        let parsed = PasswordHash::new(&config.target).map_err(|error| {
            HashSearchError::Invalid(format!("invalid encoded password hash: {error}"))
        })?;
        validate_phc_cost(
            &config.algorithm,
            &parsed,
            config.threads,
            config.memory_budget_mib,
        )?;
        Some(parsed)
    } else {
        None
    };
    if config.algorithm == "bcrypt" {
        validate_bcrypt_cost(&config.target)?;
    }
    if let Some(length) = expected_length {
        if target.len() != length {
            return Err(HashSearchError::Invalid(format!(
                "{} requires a {}-byte hexadecimal digest",
                config.algorithm, length
            )));
        }
    }
    let is_pbkdf2 = matches!(
        config.algorithm.as_str(),
        "pbkdf2-sha1" | "pbkdf2-sha256" | "pbkdf2-sha512"
    );
    if is_pbkdf2 {
        if config
            .salt
            .as_deref()
            .is_none_or(|salt| salt.is_empty() || salt.len() > 1_024)
        {
            return Err(HashSearchError::Invalid(
                "PBKDF2 requires a non-empty salt".into(),
            ));
        }
        if !config
            .rounds
            .is_some_and(|value| (1..=10_000_000).contains(&value))
        {
            return Err(HashSearchError::Invalid(
                "PBKDF2 rounds must be between 1 and 10000000".into(),
            ));
        }
    } else if config.salt.is_some() || config.rounds.is_some() {
        return Err(HashSearchError::Invalid(
            "salt and rounds are only valid with PBKDF2 algorithms".into(),
        ));
    }
    let checkpoint_path = config.checkpoint_path.as_deref().map(PathBuf::from);
    let fingerprint = checkpoint_fingerprint(config);
    let _checkpoint_lock = checkpoint_path
        .as_deref()
        .map(checkpoint::CheckpointLock::acquire)
        .transpose()
        .map_err(|error| HashSearchError::Checkpoint(error.to_string()))?;
    let mut next = if let Some(path) = checkpoint_path.as_deref().filter(|path| path.exists()) {
        checkpoint::load(path, "hash", &fingerprint, space.size())
            .map_err(|error| HashSearchError::Checkpoint(error.to_string()))?
    } else {
        0
    };
    let resumed_from = next;
    let started = Instant::now();
    let mut progress = Progress::new(config.quiet, next);
    let mut found = None;
    let mut tested_this_run = 0_u128;
    let workers = config
        .threads
        .clamp(1, crate::limits::MAX_WORKERS)
        .min(space.size().min(crate::limits::CHECKPOINT_BATCH_SIZE) as usize)
        .max(1);

    while next < space.size() {
        let end = next
            .saturating_add(crate::limits::CHECKPOINT_BATCH_SIZE)
            .min(space.size());
        let batch = execute_batch(&space, next, end, workers, &|candidate| {
            Ok(verify_candidate(
                &config.algorithm,
                candidate.as_bytes(),
                &target,
                &config.target,
                parsed_password_hash.as_ref(),
                config.salt.as_deref(),
                config.rounds,
            ))
        })
        .map_err(|error| HashSearchError::Worker(error.to_string()))?;
        tested_this_run = tested_this_run
            .checked_add(batch.tested)
            .ok_or(HashSearchError::Overflow)?;
        if crate::cancellation::is_requested() {
            if let Some(path) = checkpoint_path.as_deref() {
                checkpoint::save(path, "hash", &fingerprint, space.size(), next)
                    .map_err(|error| HashSearchError::Checkpoint(error.to_string()))?;
            }
            let message = if checkpoint_path.is_some() {
                "operation interrupted; the active batch will be retried from the saved checkpoint"
            } else {
                "operation interrupted; no checkpoint was configured, so a new run starts from the beginning"
            };
            return Err(HashSearchError::Worker(message.into()));
        }
        next = end;
        progress.update(resumed_from + tested_this_run, space.size());
        if batch.found.is_some() {
            found = batch.found;
            break;
        }
        if let Some(path) = checkpoint_path.as_deref() {
            checkpoint::save(path, "hash", &fingerprint, space.size(), next)
                .map_err(|error| HashSearchError::Checkpoint(error.to_string()))?;
        }
    }
    progress.finish();
    if let Some(path) = checkpoint_path.as_deref() {
        if found.is_some() || next >= space.size() {
            remove_checkpoint(path);
        }
    }
    let tested = tested_this_run;
    Ok(HashSearchReport {
        found,
        tested,
        keyspace: space.size(),
        elapsed_nanos: started.elapsed().as_nanos(),
        workers,
        resumed_from,
    })
}

fn validate_bcrypt_cost(encoded: &str) -> Result<(), HashSearchError> {
    let cost = encoded
        .split('$')
        .nth(2)
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| HashSearchError::Invalid("invalid bcrypt cost field".into()))?;
    if !(4..=16).contains(&cost) {
        return Err(HashSearchError::Invalid(
            "bcrypt cost must be between 4 and 16 to keep per-candidate resource use bounded"
                .into(),
        ));
    }
    Ok(())
}

fn validate_phc_cost(
    algorithm: &str,
    hash: &PasswordHash<'_>,
    threads: usize,
    memory_budget_mib: usize,
) -> Result<(), HashSearchError> {
    let params = &hash.params;
    let (within_limits, memory_per_worker_kib) = if algorithm == "argon2" {
        let memory = params.get_decimal("m").unwrap_or(0);
        let iterations = params.get_decimal("t").unwrap_or(0);
        let lanes = params.get_decimal("p").unwrap_or(0);
        (
            (8..=65_536).contains(&memory)
                && (1..=10).contains(&iterations)
                && (1..=8).contains(&lanes),
            u64::from(memory),
        )
    } else {
        let log_n = params.get_decimal("ln").unwrap_or(0);
        let r = params.get_decimal("r").unwrap_or(0);
        let p = params.get_decimal("p").unwrap_or(0);
        (
            (1..=16).contains(&log_n) && (1..=8).contains(&r) && (1..=4).contains(&p),
            if (1..=16).contains(&log_n) {
                ((1_u64 << log_n)
                    .saturating_mul(u64::from(r))
                    .saturating_add(u64::from(p).saturating_mul(u64::from(r))))
                    / 8
            } else {
                u64::MAX
            },
        )
    };
    if !within_limits
        || memory_per_worker_kib.saturating_mul(threads as u64)
            > (memory_budget_mib as u64).saturating_mul(1024)
    {
        return Err(HashSearchError::Invalid(format!(
            "{algorithm} parameters exceed cravdata resource limits (Argon2: m=8..65536 KiB, t=1..10, p=1..8; scrypt: ln=1..16, r=1..8, p=1..4; aggregate memory across workers: configured budget of {memory_budget_mib} MiB)"
        )));
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn checkpoint_fingerprint(config: &HashSearchConfig) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}",
        config.algorithm,
        config.target.to_ascii_lowercase(),
        config.salt.as_deref().map(hex_encode).unwrap_or_default(),
        config.rounds.unwrap_or_default(),
        config.charset,
        config.min_len,
        config.max_len
    )
}

fn remove_checkpoint(path: &Path) {
    let _ = std::fs::remove_file(path);
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(format!(".tmp.{}", std::process::id()));
    let _ = std::fs::remove_file(PathBuf::from(temporary));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> HashSearchConfig {
        HashSearchConfig {
            algorithm: "sha256".into(),
            target: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            salt: None,
            rounds: None,
            charset: "abc".into(),
            min_len: 1,
            max_len: 3,
            threads: 2,
            checkpoint_path: None,
            quiet: true,
            memory_budget_mib: crate::limits::DEFAULT_MEMORY_BUDGET_MIB,
        }
    }
    #[test]
    fn finds_known_sha256_candidate() {
        assert_eq!(search(&config()).unwrap().found.as_deref(), Some("abc"));
    }
    #[test]
    fn supports_every_advertised_digest_algorithm() {
        let vectors = [
            ("md5", "900150983cd24fb0d6963f7d28e17f72"),
            ("sha1", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (
                "sha224",
                "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7",
            ),
            (
                "sha256",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "sha384",
                "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
            ),
            (
                "sha512",
                "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
            ),
        ];
        for (algorithm, target) in vectors {
            let mut value = config();
            value.algorithm = algorithm.into();
            value.target = target.into();
            assert_eq!(
                search(&value).unwrap().found.as_deref(),
                Some("abc"),
                "{algorithm}"
            );
        }
    }
    #[test]
    fn verifies_pbkdf2_sha1_and_sha256_test_vectors() {
        let vectors = [
            ("pbkdf2-sha1", "0c60c80f961f0e71f3a9b524af6012062fe037a6"),
            (
                "pbkdf2-sha256",
                "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b",
            ),
            (
                "pbkdf2-sha512",
                "867f70cf1ade02cff3752599a3a53dc4af34c7a669815ae5d513554e1c8cf252c02d470a285a0501bad999bfe943c08f050235d7d68b1da55e63f73b60a57fce",
            ),
        ];
        for (algorithm, target) in vectors {
            let value = HashSearchConfig {
                algorithm: algorithm.into(),
                target: target.into(),
                salt: Some(b"salt".to_vec()),
                rounds: Some(1),
                charset: "pasword".into(),
                min_len: 8,
                max_len: 8,
                threads: 2,
                checkpoint_path: None,
                quiet: true,
                memory_budget_mib: crate::limits::DEFAULT_MEMORY_BUDGET_MIB,
            };
            assert_eq!(
                search(&value).unwrap().found.as_deref(),
                Some("password"),
                "{algorithm}"
            );
        }
    }
    #[test]
    fn matches_rfc6070_pbkdf2_hmac_sha1_iteration_two_vector() {
        let value = HashSearchConfig {
            algorithm: "pbkdf2-sha1".into(),
            target: "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957".into(),
            salt: Some(b"salt".to_vec()),
            rounds: Some(2),
            charset: "pasword".into(),
            min_len: 8,
            max_len: 8,
            threads: 1,
            checkpoint_path: None,
            quiet: true,
            memory_budget_mib: crate::limits::DEFAULT_MEMORY_BUDGET_MIB,
        };
        assert_eq!(search(&value).unwrap().found.as_deref(), Some("password"));
    }

    #[test]
    fn matches_rfc7914_scrypt_empty_password_vector() {
        let params = scrypt::Params::new(4, 1, 1, 64).unwrap();
        let mut output = [0_u8; 64];
        scrypt::scrypt(b"", b"", &params, &mut output).unwrap();
        assert_eq!(
            hex_encode(&output),
            "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906"
        );
    }

    #[test]
    fn resumes_from_checkpoint_without_skipping_the_match() {
        let mut value = config();
        value.checkpoint_path = Some(
            std::env::temp_dir()
                .join(format!("cravdata-hash-resume-{}.state", std::process::id()))
                .to_string_lossy()
                .into_owned(),
        );
        let path = PathBuf::from(value.checkpoint_path.as_deref().unwrap());
        let space = CandidateSpace::new(&value.charset, value.min_len, value.max_len).unwrap();
        checkpoint::save(
            &path,
            "hash",
            &checkpoint_fingerprint(&value),
            space.size(),
            12,
        )
        .unwrap();
        let report = search(&value).unwrap();
        assert_eq!(report.found.as_deref(), Some("abc"));
        assert_eq!(report.resumed_from, 12);
        assert!(!path.exists());
    }
    #[test]
    fn pbkdf2_checkpoint_fingerprint_includes_salt_and_rounds() {
        let mut value = HashSearchConfig {
            algorithm: "pbkdf2-sha256".into(),
            target: "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b".into(),
            salt: Some(b"salt".to_vec()),
            rounds: Some(1),
            charset: "pasword".into(),
            min_len: 8,
            max_len: 8,
            threads: 2,
            checkpoint_path: None,
            quiet: true,
            memory_budget_mib: crate::limits::DEFAULT_MEMORY_BUDGET_MIB,
        };
        let fingerprint = checkpoint_fingerprint(&value);
        value.rounds = Some(2);
        assert_ne!(fingerprint, checkpoint_fingerprint(&value));
        value.rounds = Some(1);
        value.salt = Some(b"other".to_vec());
        assert_ne!(fingerprint, checkpoint_fingerprint(&value));
    }
    #[test]
    fn rejects_digest_with_wrong_length() {
        let mut value = config();
        value.target = "abcd".into();
        assert!(search(&value).unwrap_err().to_string().contains("32-byte"));
    }
    #[test]
    fn rejects_non_hexadecimal_digest() {
        let mut value = config();
        value.target = "zz".into();
        assert!(search(&value).is_err());
    }
    #[test]
    fn searches_complete_keyspace_when_no_match_exists() {
        let mut value = config();
        value.target = "00".repeat(32);
        assert_eq!(search(&value).unwrap().tested, 39);
    }
    #[test]
    fn rejects_memory_hard_hashes_that_exceed_the_aggregate_worker_budget() {
        let mut value = config();
        value.algorithm = "argon2".into();
        value.target = "$argon2id$v=19$m=65536,t=1,p=1$c2FsdHNhbHQ$AAAAAAAAAAAAAAAAAAAAAA".into();
        value.threads = 8;
        let error = search(&value).unwrap_err().to_string();
        assert!(error.contains("aggregate memory"));
    }

    #[test]
    fn verifies_bcrypt_scrypt_and_argon2_encoded_hashes() {
        use password_hash::{PasswordHasher, SaltString};
        let bcrypt_hash = bcrypt::hash("aaa", 4).unwrap();
        let salt = SaltString::from_b64("c2FsdHNhbHQ").unwrap();
        let scrypt_hash = scrypt::Scrypt
            .hash_password_customized(
                b"aaa",
                None,
                None,
                scrypt::Params::new(10, 1, 1, 32).unwrap(),
                &salt,
            )
            .unwrap()
            .to_string();
        let mut vectors = vec![("bcrypt", bcrypt_hash), ("scrypt", scrypt_hash)];
        for algorithm in [
            argon2::Algorithm::Argon2d,
            argon2::Algorithm::Argon2i,
            argon2::Algorithm::Argon2id,
        ] {
            for version in [argon2::Version::V0x10, argon2::Version::V0x13] {
                let params = argon2::Params::new(8, 1, 1, None).unwrap();
                let hasher = argon2::Argon2::new(algorithm, version, params);
                let target = hasher.hash_password(b"aaa", &salt).unwrap().to_string();
                vectors.push(("argon2", target));
            }
        }
        for (algorithm, target) in vectors {
            let mut value = config();
            value.algorithm = algorithm.into();
            value.target = target.clone();
            value.charset = "a".into();
            value.min_len = 3;
            value.max_len = 3;
            assert_eq!(
                search(&value).unwrap().found.as_deref(),
                Some("aaa"),
                "{algorithm}: {target}"
            );
        }
    }

    #[test]
    fn verifies_bcrypt_legacy_prefixes_and_long_password_truncation() {
        let vectors = [
            (
                "password",
                "$2a$04$UuTkLRZZ6QofpDOlMz32MuuxEHA43WOemOYHPz6.SjsVsyO1tDU96",
            ),
            (
                "password",
                "$2y$04$UuTkLRZZ6QofpDOlMz32MuuxEHA43WOemOYHPz6.SjsVsyO1tDU96",
            ),
            (
                "correctbatteryhorsestapler",
                "$2b$04$EGdrhbKUv8Oc9vGiXX0HQOxSg445d458Muh7DAHskb6QbtCvdxcie",
            ),
        ];
        for (password, target) in vectors {
            assert!(verify_candidate(
                "bcrypt",
                password.as_bytes(),
                &[],
                target,
                None,
                None,
                None
            ));
        }
        let long_password = "x".repeat(100);
        let long_hash = "$2a$05$......................YgIDy4hFBdVlc/6LHnD9mX488r9cLd2";
        assert!(verify_candidate(
            "bcrypt",
            long_password.as_bytes(),
            &[],
            long_hash,
            None,
            None,
            None
        ));
    }

    #[test]
    fn rejects_excessive_encoded_hash_costs() {
        let mut value = config();
        value.algorithm = "bcrypt".into();
        value.target = "$2b$31$.....................................................".into();
        assert!(search(&value).unwrap_err().to_string().contains("cost"));
    }
}
