mod cli;
mod config;
mod ui;
use std::process::ExitCode;
use cli::{parse, CliAction};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => { eprintln!("{message}"); ExitCode::FAILURE }
    }
}
fn run() -> Result<(), String> {
    match parse(std::env::args().skip(1))? {
        CliAction::Help(mode) => { print!("{}", ui::help(mode)); Ok(()) }
        CliAction::Run(settings) => {
            settings.validate()?;
            if settings.verbose { print!("{}", ui::settings(&settings)); }
            // The original C revision only parsed and displayed configuration.
            Ok(())
        }
    }
}
