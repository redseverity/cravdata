use crate::{
    cli::Mode,
    config::Settings,
    engine::{
        BenchmarkReport,
        file::{FileSearchConfig, FileSearchReport},
        hash::{HashSearchConfig, HashSearchReport},
    },
};

pub fn help(mode: Mode) -> String {
    let (header, usage, mode_options) = match mode {
        Mode::Hash => (
            "Cravdata - Offline Hash Search",
            "Usage:\n  cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 8 [options] TARGET_DIGEST\n\nSupported direct digests: md5, sha1, sha224, sha256, sha384, sha512. PBKDF2 variants require --salt and --rounds. Encoded bcrypt, scrypt and Argon2 hashes are also supported.\n",
            "      --checkpoint <path>  Save and resume hash-search progress\n  -a, --algorithm <name>   Select digest or password-hash algorithm\n      --salt <hex>         PBKDF2 salt (required for PBKDF2)\n      --rounds <count>     PBKDF2 iterations (1-10000000)\n      --memory-budget-mib N Memory budget for memory-hard hashes (128-65536 MiB)\n",
        ),
        Mode::File => (
            "Cravdata - Offline Protected File Search",
            "Usage:\n  cravdata file --charset abc123 --min 1 --max 8 [options] TARGET_FILE\n\nThe format is detected automatically. Supported backends: ZIP and supported archives through libarchive, RAR through optional unrar, 7z through native Rust AES-256, PDFs through native qpdf, and encrypted Office documents through optional msoffcrypto-tool.\n",
            "      --checkpoint <path>  Save and resume file-search progress\n      --max-file-size-mib N Maximum input file size (0 = unlimited; default 2048 MiB)\n      --max-archive-entries N Maximum archive entry count\n      --max-entry-size-mib N Maximum expanded entry size\n      --max-expanded-size-mib N Maximum total expanded size\n      --validator-timeout-secs N Per-validator timeout\n      --memory-budget-mib N File worker memory/concurrency budget\n",
        ),
        Mode::Default => (
            "Cravdata - CPU Keyspace Benchmark",
            "Usage:\n  cravdata [options]\n\nRuns the deterministic keyspace benchmark.\n",
            "  -n, --iterations <num>   Maximum benchmark iterations\n",
        ),
    };
    format!(
        "{header}\n\n{usage}\nOptions:\n  -m, --min <length>       Minimum candidate length (1-10000)\n  -x, --max <length>       Maximum candidate length (1-10000)\n  -t, --threads <num>      Worker threads (1-64)\n  -c, --charset <str>      Unique candidate symbols (required)\n  -q, --quiet              Suppress progress and detailed output\n  -v, --verbose            Show effective non-secret configuration\n      --json               Print a machine-readable JSON report\n      --report-json <path> Write a JSON summary without recovered passwords\n{mode_options}  -V, --version            Display version\n  -h, --help               Display this help\n\nUse only files and hashes you own or are authorized to assess.\n"
    )
}

pub fn settings(settings: &Settings) -> String {
    let mut output = format!(
        "Mode: {}\nMinimum length: {}\nMaximum length: {}\nThreads: {}\nCharset symbols: {}\n",
        settings.mode.as_str(),
        settings.min,
        settings.max,
        settings.threads,
        settings.charset.as_deref().unwrap_or("").chars().count()
    );
    output.push_str(&format!(
        "Memory budget (MiB): {}\n",
        settings.resources.memory_budget_mib
    ));
    if settings.mode == Mode::File {
        output.push_str(&format!(
            "Maximum input file (MiB): {}\nMaximum archive entries: {}\nMaximum expanded entry (MiB): {}\nMaximum expanded total (MiB): {}\nValidator timeout (seconds): {}\n",
            if settings.resources.max_input_file_bytes == 0 {
                "unlimited".to_owned()
            } else {
                (settings.resources.max_input_file_bytes / (1024 * 1024)).to_string()
            },
            settings.resources.max_archive_entries,
            settings.resources.max_entry_uncompressed_bytes / (1024 * 1024),
            settings.resources.max_total_uncompressed_bytes / (1024 * 1024),
            settings.resources.validator_timeout_secs,
        ));
    }
    if settings.mode == Mode::Hash {
        output.push_str(&format!("Algorithm: {}\n", settings.hash.algorithm));
        if let Some(salt) = settings.hash.salt.as_deref() {
            output.push_str(&format!(
                "Salt (hex): {salt}\nRounds: {}\n",
                settings.hash.rounds.unwrap_or_default()
            ));
        }
    }
    output
}
pub fn benchmark(report: &BenchmarkReport) -> String {
    format!(
        "Keyspace: {}\nIterations: {}\nWorkers: {}\nElapsed: {:.3} ms\nChecksum: {:#018x}\n",
        report.keyspace_size,
        report.iterations,
        report.workers,
        report.elapsed_nanos as f64 / 1_000_000.0,
        report.checksum
    )
}

pub fn hash_json(
    config: &HashSearchConfig,
    report: &HashSearchReport,
    include_password: bool,
) -> String {
    let password = if include_password {
        report
            .found
            .as_deref()
            .map(|value| format!(",\"password\":\"{}\"", escape(value)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let salt = config
        .salt
        .as_deref()
        .map(|value| {
            format!(
                "\"{}\"",
                value
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            )
        })
        .unwrap_or_else(|| "null".into());
    format!(
        "{{\"mode\":\"hash\",\"algorithm\":\"{}\",\"salt_hex\":{},\"rounds\":{},\"status\":\"{}\",\"keyspace\":{},\"candidates_tested\":{},\"workers\":{},\"resumed_from\":{},\"elapsed_ms\":{:.3},\"candidates_per_second\":{:.3},\"password_found\":{}{}}}",
        escape(&config.algorithm),
        salt,
        config
            .rounds
            .map(|value| value.to_string())
            .unwrap_or_else(|| "null".into()),
        if report.found.is_some() {
            "match"
        } else {
            "exhausted"
        },
        report.keyspace,
        report.tested,
        report.workers,
        report.resumed_from,
        report.elapsed_nanos as f64 / 1_000_000.0,
        report.tested as f64 / (report.elapsed_nanos as f64 / 1_000_000_000.0).max(0.000_001),
        report.found.is_some(),
        password
    )
}
pub fn file_json(
    config: &FileSearchConfig,
    report: &FileSearchReport,
    include_password: bool,
) -> String {
    let password = if include_password {
        report
            .found
            .as_deref()
            .map(|value| format!(",\"password\":\"{}\"", escape(value)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    format!(
        "{{\"mode\":\"file\",\"target\":\"{}\",\"format\":\"{}\",\"status\":\"{}\",\"keyspace\":{},\"candidates_tested\":{},\"workers\":{},\"resumed_from\":{},\"elapsed_ms\":{:.3},\"candidates_per_second\":{:.3},\"password_found\":{}{}}}",
        escape(&config.path),
        report.format.as_str(),
        if report.found.is_some() {
            "match"
        } else {
            "exhausted"
        },
        report.keyspace,
        report.tested,
        report.workers,
        report.resumed_from,
        report.elapsed_nanos as f64 / 1_000_000.0,
        report.tested as f64 / (report.elapsed_nanos as f64 / 1_000_000_000.0).max(0.000_001),
        report.found.is_some(),
        password
    )
}
fn escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            value if value.is_control() => output.push_str(&format!("\\u{:04x}", value as u32)),
            value => output.push(value),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_escapes_control_characters() {
        assert_eq!(escape("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }
}
