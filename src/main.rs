mod cli;
mod config;
mod engine;
mod ui;
use cli::{parse,CliAction,Mode};
use config::Settings;
use engine::{run_benchmark,EngineConfig,hash::{search,HashSearchConfig},file::{search as search_file,FileSearchConfig},pdf::{search as search_pdf,PdfSearchConfig}};
use std::process::ExitCode;
fn main()->ExitCode{match run(){Ok(())=>ExitCode::SUCCESS,Err(message)=>{eprintln!("{message}");ExitCode::FAILURE}}}
fn run()->Result<(),String>{match parse(std::env::args().skip(1))?{CliAction::Help(mode)=>{print!("{}",ui::help(mode));Ok(())},CliAction::Run(settings)=>execute(settings)}}
fn execute(settings:Settings)->Result<(),String>{
    settings.validate()?;
    if settings.mode==Mode::Hash{
        let config=HashSearchConfig{
            algorithm:settings.hash.algorithm.clone(),target:settings.hash.target_hash.clone().unwrap_or_default(),
            charset:settings.charset.clone().unwrap_or_default(),min_len:settings.min as usize,max_len:settings.max as usize,
            threads:settings.threads as usize,
            checkpoint_path:settings.checkpoint_path.clone(),
        };
        let report=search(&config).map_err(|e|format!("hash search error: {e}"))?;
        print!("Algorithm: {}\nKeyspace: {}\nCandidates tested (including resumed work): {}\nWorkers: {}\nLimit: {}\nResumed from index: {}\nElapsed: {:.3} ms\n",
            config.algorithm,report.keyspace,report.tested,report.workers,"disabled (unlimited by default)",report.resumed_from,report.elapsed_nanos as f64/1_000_000.0);
        if let Some(path)=&config.checkpoint_path{println!("Checkpoint: {path} (saved after completed batches; removed on completion or match)");}
        match report.found{Some(candidate)=>println!("[MATCH] Candidate found: {candidate}"),None if report.limit_reached=>println!("[LIMIT] Search paused at the configured iteration limit; checkpoint retained if enabled."),None=>println!("[NO MATCH] No candidate in the searched keyspace matched.")};
        return Ok(());
    }
    if settings.mode==Mode::File {
        let config=FileSearchConfig{
            path:settings.file.target_file.clone().unwrap_or_default(),
            charset:settings.charset.clone().unwrap_or_default(),
            min_len:settings.min as usize,max_len:settings.max as usize,
            threads:settings.threads as usize,
            checkpoint_path:settings.checkpoint_path.clone(),
        };
        let report=search_file(&config).map_err(|e|format!("file search error: {e}"))?;
        println!("Archive: {}\nKeyspace: {}\nCandidates tested: {}\nWorkers: {}\nResumed from index: {}\nElapsed: {:.3} ms",
            config.path,report.keyspace,report.tested,report.workers,report.resumed_from,report.elapsed_nanos as f64/1_000_000.0);
        if let Some(path)=&config.checkpoint_path{println!("Checkpoint: {path} (saved every 50,000 candidates; removed on match or completion)");}
        match report.found { Some(password)=>println!("[MATCH] Password found: {password}"), None=>println!("[NO MATCH] No password in the configured keyspace was verified.") }
        return Ok(());
    }
    if settings.mode==Mode::Pdf {
        let config=PdfSearchConfig{
            path:settings.file.target_file.clone().unwrap_or_default(),
            charset:settings.charset.clone().unwrap_or_default(),
            min_len:settings.min as usize,max_len:settings.max as usize,
            threads:settings.threads as usize,
            checkpoint_path:settings.checkpoint_path.clone(),
        };
        let report=search_pdf(&config).map_err(|e|format!("PDF search error: {e}"))?;
        println!("PDF: {}\nKeyspace: {}\nCandidates tested: {}\nWorkers: {}\nResumed from index: {}\nElapsed: {:.3} ms",
            config.path,report.keyspace,report.tested,report.workers,report.resumed_from,report.elapsed_nanos as f64/1_000_000.0);
        if let Some(path)=&config.checkpoint_path{println!("Checkpoint: {path} (saved every 50,000 candidates; removed on match or completion)");}
        match report.found { Some(password)=>println!("[MATCH] PDF password found: {password}"), None=>println!("[NO MATCH] No password in the configured keyspace was verified.") }
        return Ok(());
    }
    let charset=settings.charset.as_deref().ok_or_else(||"missing charset".to_owned())?;
    let config=EngineConfig{charset:charset.to_owned(),min_len:settings.min as usize,max_len:settings.max as usize,threads:settings.threads as usize,iteration_limit:settings.iteration_limit};
    let report=run_benchmark(&config).map_err(|e|format!("engine error: {e}"))?;
    if settings.verbose{print!("{}",ui::settings(&settings));}
    print!("{}",ui::benchmark(&report));Ok(())
}
