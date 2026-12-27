use crate::{
    cancellation,
    cli::{CliAction, Mode, parse},
    config::Settings,
    engine::{
        EngineConfig,
        file::{FileSearchConfig, search as search_file},
        hash::{HashSearchConfig, search as search_hash},
        run_benchmark,
    },
    ui,
};
use std::process::ExitCode;

pub fn run() -> ExitCode {
    if let Err(error) = ctrlc::set_handler(cancellation::request) {
        eprintln!("error: could not install graceful interruption handler: {error}");
        return ExitCode::FAILURE;
    }
    match run_cli() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli() -> Result<ExitCode, String> {
    match parse(std::env::args().skip(1))? {
        CliAction::Help(mode) => {
            print!("{}", ui::help(mode));
            Ok(ExitCode::SUCCESS)
        }
        CliAction::Version => {
            println!("cravdata {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        CliAction::Run(settings) => execute(*settings),
    }
}

fn execute(settings: Settings) -> Result<ExitCode, String> {
    ensure_report_path_safe(&settings)?;
    match settings.mode {
        Mode::Hash => {
            let config = HashSearchConfig {
                algorithm: settings.hash.algorithm.clone(),
                target: settings.hash.target_hash.clone().unwrap_or_default(),
                salt: settings.hash.salt.as_deref().and_then(decode_hex),
                rounds: settings.hash.rounds.map(|value| value as u32),
                charset: settings.charset.clone().unwrap_or_default(),
                min_len: settings.min,
                max_len: settings.max,
                threads: settings.threads,
                checkpoint_path: settings.checkpoint_path.clone(),
                quiet: settings.quiet || settings.json || settings.report_json.is_some(),
                memory_budget_mib: settings.resources.memory_budget_mib,
            };
            let report = search_hash(&config).map_err(|error| error.to_string())?;
            let matched = report.found.is_some();
            if settings.verbose && !settings.quiet && !settings.json {
                print!("{}", ui::settings(&settings));
            }
            let json = ui::hash_json(&config, &report, false);
            emit_report(&settings, &json)?;
            if settings.json {
                println!("{}", ui::hash_json(&config, &report, true));
            } else if settings.quiet {
                println!(
                    "{}",
                    report
                        .found
                        .as_deref()
                        .map(|value| format!("[MATCH] {value}"))
                        .unwrap_or_else(|| "[NO MATCH]".into())
                );
            } else {
                println!("Algorithm: {}", config.algorithm);
                if let (Some(salt), Some(rounds)) = (config.salt.as_deref(), config.rounds) {
                    println!(
                        "Salt (hex): {}\nRounds: {rounds}",
                        salt.iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>()
                    );
                }
                println!(
                    "Keyspace: {}\nCandidates tested: {}\nWorkers: {}\nResumed from index: {}\nElapsed: {:.3} ms\nSpeed: {:.0} candidates/s",
                    report.keyspace,
                    report.tested,
                    report.workers,
                    report.resumed_from,
                    report.elapsed_nanos as f64 / 1_000_000.0,
                    rate(report.tested, report.elapsed_nanos)
                );
                match &report.found {
                    Some(password) => println!("[MATCH] Candidate found: {password}"),
                    None => println!("[NO MATCH] The configured keyspace was exhausted."),
                }
            }
            Ok(if matched {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Mode::File => {
            let config = FileSearchConfig {
                path: settings.file.target_file.clone().unwrap_or_default(),
                charset: settings.charset.clone().unwrap_or_default(),
                min_len: settings.min,
                max_len: settings.max,
                threads: settings.threads,
                checkpoint_path: settings.checkpoint_path.clone(),
                quiet: settings.quiet || settings.json || settings.report_json.is_some(),
                resources: settings.resources.clone(),
            };
            let report = search_file(&config).map_err(|error| error.to_string())?;
            let matched = report.found.is_some();
            if settings.verbose && !settings.quiet && !settings.json {
                print!("{}", ui::settings(&settings));
            }
            let json = ui::file_json(&config, &report, false);
            emit_report(&settings, &json)?;
            if settings.json {
                println!("{}", ui::file_json(&config, &report, true));
            } else if settings.quiet {
                println!(
                    "{}",
                    report
                        .found
                        .as_deref()
                        .map(|value| format!("[MATCH] {value}"))
                        .unwrap_or_else(|| "[NO MATCH]".into())
                );
            } else {
                println!(
                    "File: {}\nFormat: {}\nKeyspace: {}\nCandidates tested: {}\nWorkers: {}\nResumed from index: {}\nElapsed: {:.3} ms\nSpeed: {:.0} candidates/s",
                    config.path,
                    report.format.as_str(),
                    report.keyspace,
                    report.tested,
                    report.workers,
                    report.resumed_from,
                    report.elapsed_nanos as f64 / 1_000_000.0,
                    rate(report.tested, report.elapsed_nanos)
                );
                match &report.found {
                    Some(password) => println!("[MATCH] Password found: {password}"),
                    None => println!("[NO MATCH] The configured keyspace was exhausted."),
                }
            }
            Ok(if matched {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Mode::Default => {
            let config = EngineConfig {
                charset: settings.charset.clone().unwrap_or_default(),
                min_len: settings.min,
                max_len: settings.max,
                threads: settings.threads,
                iteration_limit: settings.iteration_limit,
            };
            let report = run_benchmark(&config).map_err(|error| error.to_string())?;
            if settings.json {
                println!(
                    "{{\"mode\":\"benchmark\",\"keyspace\":{},\"iterations\":{},\"workers\":{},\"checksum\":\"{:#018x}\",\"elapsed_ms\":{:.3}}}",
                    report.keyspace_size,
                    report.iterations,
                    report.workers,
                    report.checksum,
                    report.elapsed_nanos as f64 / 1_000_000.0
                );
            } else {
                if settings.verbose && !settings.quiet {
                    print!("{}", ui::settings(&settings));
                }
                if !settings.quiet {
                    print!("{}", ui::benchmark(&report));
                    println!(
                        "Speed: {:.0} iterations/s",
                        rate(u128::from(report.iterations), report.elapsed_nanos)
                    );
                } else {
                    println!("{} iterations completed", report.iterations);
                }
            }
            if let Some(path) = settings.report_json.as_deref() {
                let content = format!(
                    "{{\"mode\":\"benchmark\",\"keyspace\":{},\"iterations\":{},\"workers\":{},\"checksum\":\"{:#018x}\",\"elapsed_ms\":{:.3}}}\n",
                    report.keyspace_size,
                    report.iterations,
                    report.workers,
                    report.checksum,
                    report.elapsed_nanos as f64 / 1_000_000.0
                );
                write_report(path, &content)?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn decode_hex(value: &str) -> Option<Vec<u8>> {
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let text = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(text, 16).ok()
        })
        .collect()
}

fn rate(candidates: u128, elapsed_nanos: u128) -> f64 {
    candidates as f64 / (elapsed_nanos as f64 / 1_000_000_000.0).max(0.000_001)
}
fn emit_report(settings: &Settings, json: &str) -> Result<(), String> {
    if let Some(path) = settings.report_json.as_deref() {
        write_report(path, &format!("{json}\n"))?;
    }
    Ok(())
}
fn write_report(path: &str, content: &str) -> Result<(), String> {
    let target = std::path::Path::new(path);
    let mut temporary = target.as_os_str().to_os_string();
    temporary.push(format!(".tmp.{}", std::process::id()));
    let temporary = std::path::PathBuf::from(temporary);
    let result = (|| {
        use std::io::Write;
        let _ = std::fs::remove_file(&temporary);
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, target)?;
        let parent = target
            .parent()
            .filter(|value| !value.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        std::fs::File::open(parent)?.sync_all()?;
        Ok::<(), std::io::Error>(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|error| format!("could not write JSON report: {error}"))
}

fn normalized_path(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return Ok(canonical);
    }
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| "report path must name a file".to_owned())?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|error| format!("report directory is unavailable: {error}"))?;
    Ok(parent.join(name))
}

fn ensure_report_path_safe(settings: &Settings) -> Result<(), String> {
    let Some(report) = settings.report_json.as_deref() else {
        return Ok(());
    };
    let report = normalized_path(std::path::Path::new(report))?;
    if report.is_dir() {
        return Err("JSON report path must be a file, not a directory".into());
    }
    if let Some(target) = settings.file.target_file.as_deref() {
        if settings.mode == Mode::File && report == normalized_path(std::path::Path::new(target))? {
            return Err("JSON report path must not overwrite the target file".into());
        }
    }
    if let Some(checkpoint) = settings.checkpoint_path.as_deref() {
        let checkpoint_path = normalized_path(std::path::Path::new(checkpoint))?;
        let lock_path = std::path::PathBuf::from(format!("{}.lock", checkpoint_path.display()));
        if report == checkpoint_path || report == lock_path {
            return Err("JSON report path must not overwrite the checkpoint or its lock".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_report_paths_that_alias_targets_or_checkpoints() {
        let target =
            std::env::temp_dir().join(format!("cravdata-report-target-{}", std::process::id()));
        std::fs::write(&target, b"target").unwrap();
        let target_text = target.to_string_lossy().into_owned();
        let settings = Settings {
            mode: Mode::File,
            report_json: Some(target_text.clone()),
            file: crate::config::FileSettings {
                target_file: Some(target_text),
            },
            ..Settings::default()
        };
        assert!(
            ensure_report_path_safe(&settings)
                .unwrap_err()
                .contains("target file")
        );
        let _ = std::fs::remove_file(target);
    }
}
