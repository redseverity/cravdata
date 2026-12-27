mod cli;
mod config;
mod engine;
mod ui;

use cli::{parse, CliAction, Mode};
use config::Settings;
use engine::{run_benchmark, EngineConfig};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    match parse(std::env::args().skip(1))? {
        CliAction::Help(mode) => {
            print!("{}", ui::help(mode));
            Ok(())
        }
        CliAction::Run(settings) => execute(settings),
    }
}

fn execute(settings: Settings) -> Result<(), String> {
    settings.validate()?;
    if settings.mode != Mode::Default {
        return Err("hash/file execution is not implemented; this build only benchmarks the default keyspace".to_owned());
    }
    let charset = settings.charset.as_deref().ok_or_else(|| "missing charset".to_owned())?;
    let config = EngineConfig {
        charset: charset.to_owned(),
        min_len: settings.min as usize,
        max_len: settings.max as usize,
        threads: settings.threads as usize,
        iteration_limit: settings.iteration_limit,
    };
    let report = run_benchmark(&config).map_err(|error| format!("engine error: {error}"))?;
    if settings.verbose {
        print!("{}", ui::settings(&settings));
    }
    print!("{}", ui::benchmark(&report));
    Ok(())
}
