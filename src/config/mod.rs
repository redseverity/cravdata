use crate::cli::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub min: i32,
    pub max: i32,
    pub threads: i32,
    pub verbose: bool,
    pub charset: Option<String>,
    pub iteration_limit: u64,
    pub hash: HashSettings,
    pub file: FileSettings,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HashSettings {
    pub md5: bool,
    pub target_hash: Option<String>,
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
            charset: None,
            iteration_limit: 1_000_000,
            hash: HashSettings::default(),
            file: FileSettings::default(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.min > self.max {
            return Err(format!(
                "[!] Option '--min / -m' cannot be greater than '--max / -x' ({} > {}).",
                self.min, self.max
            ));
        }
        if self.charset.as_deref().is_none_or(str::is_empty) {
            return Err("[!] Missing required option '--charset / -c'.".to_owned());
        }
        Ok(())
    }
}
