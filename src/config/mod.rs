use crate::cli::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub min: usize,
    pub max: usize,
    pub threads: usize,
    pub verbose: bool,
    pub quiet: bool,
    pub json: bool,
    pub report_json: Option<String>,
    pub charset: Option<String>,
    pub iteration_limit: u64,
    pub checkpoint_path: Option<String>,
    pub hash: HashSettings,
    pub file: FileSettings,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashSettings {
    pub target_hash: Option<String>,
    pub algorithm: String,
    pub salt: Option<String>,
    pub rounds: Option<usize>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSettings {
    pub target_file: Option<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Default,
            min: 1,
            max: 3,
            threads: 1,
            verbose: false,
            quiet: false,
            json: false,
            report_json: None,
            charset: None,
            iteration_limit: 1_000_000,
            checkpoint_path: None,
            hash: HashSettings {
                target_hash: None,
                algorithm: "md5".into(),
                salt: None,
                rounds: None,
            },
            file: FileSettings::default(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.min == 0
            || self.max == 0
            || self.min > self.max
            || self.max > crate::limits::MAX_CANDIDATE_LENGTH
        {
            return Err(format!(
                "--min and --max must be between 1 and {}, and --min cannot exceed --max",
                crate::limits::MAX_CANDIDATE_LENGTH
            ));
        }
        if !(1..=crate::limits::MAX_WORKERS).contains(&self.threads) {
            return Err(format!(
                "--threads must be between 1 and {}",
                crate::limits::MAX_WORKERS
            ));
        }
        let charset = self
            .charset
            .as_deref()
            .ok_or("missing required option '--charset / -c'")?;
        if charset.is_empty() {
            return Err("charset must not be empty".into());
        }
        if charset.contains(['\0', '\n', '\r']) {
            return Err("charset must not contain NUL or newline characters".into());
        }
        let mut symbols: Vec<char> = charset.chars().collect();
        if symbols.len() > crate::limits::MAX_CHARSET_SYMBOLS {
            return Err(format!(
                "charset cannot contain more than {} symbols",
                crate::limits::MAX_CHARSET_SYMBOLS
            ));
        }
        let count = symbols.len();
        symbols.sort_unstable();
        symbols.dedup();
        if symbols.len() != count {
            return Err("charset contains duplicate Unicode symbols".into());
        }
        if self.checkpoint_path.is_some() && !matches!(self.mode, Mode::Hash | Mode::File) {
            return Err("--checkpoint is only valid in hash and file modes".into());
        }
        if self.json && self.report_json.is_some() {
            return Err("--json and --report-json cannot be used together".into());
        }
        if self.mode == Mode::Hash {
            let target = self
                .hash
                .target_hash
                .as_deref()
                .ok_or("hash mode requires a target digest")?;
            let direct = matches!(
                self.hash.algorithm.as_str(),
                "md5" | "sha1" | "sha224" | "sha256" | "sha384" | "sha512"
            );
            let pbkdf2 = matches!(
                self.hash.algorithm.as_str(),
                "pbkdf2-sha1" | "pbkdf2-sha256" | "pbkdf2-sha512"
            );
            let encoded_password_hash =
                matches!(self.hash.algorithm.as_str(), "bcrypt" | "scrypt" | "argon2");
            if !direct && !pbkdf2 && !encoded_password_hash {
                return Err("unsupported hash algorithm; use md5, sha1, sha224, sha256, sha384, sha512, pbkdf2-sha1, pbkdf2-sha256, pbkdf2-sha512, bcrypt, scrypt or argon2".into());
            }
            if target.is_empty()
                || target.len() > 512
                || (direct || pbkdf2) && !target.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Err(
                    "target hash must be a valid hexadecimal digest or encoded password hash"
                        .into(),
                );
            }
            if encoded_password_hash {
                let expected_prefix = match self.hash.algorithm.as_str() {
                    "bcrypt" => {
                        target.starts_with("$2a$")
                            || target.starts_with("$2b$")
                            || target.starts_with("$2y$")
                    }
                    "scrypt" => target.starts_with("$scrypt$"),
                    "argon2" => {
                        target.starts_with("$argon2i$")
                            || target.starts_with("$argon2d$")
                            || target.starts_with("$argon2id$")
                    }
                    _ => false,
                };
                if !expected_prefix {
                    return Err(format!(
                        "target does not use the encoded format expected by {}",
                        self.hash.algorithm
                    ));
                }
                if self.hash.salt.is_some() || self.hash.rounds.is_some() {
                    return Err(
                        "--salt and --rounds are not used with encoded password hashes".into(),
                    );
                }
            }
            if pbkdf2 {
                let salt = self
                    .hash
                    .salt
                    .as_deref()
                    .ok_or("PBKDF2 requires --salt with a hexadecimal salt")?;
                if salt.is_empty()
                    || salt.len() > 2_048
                    || salt.len() % 2 != 0
                    || !salt.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(
                        "PBKDF2 salt must be a non-empty hexadecimal value of at most 1024 bytes"
                            .into(),
                    );
                }
                let rounds = self.hash.rounds.ok_or("PBKDF2 requires --rounds")?;
                if !(1..=10_000_000).contains(&rounds) {
                    return Err("PBKDF2 rounds must be between 1 and 10000000".into());
                }
            } else if self.hash.salt.is_some() || self.hash.rounds.is_some() {
                return Err("--salt and --rounds are only valid with PBKDF2 algorithms".into());
            }
        }
        if self.mode == Mode::File && self.file.target_file.as_deref().is_none_or(str::is_empty) {
            return Err("file mode requires a target file path".into());
        }
        Ok(())
    }
}
