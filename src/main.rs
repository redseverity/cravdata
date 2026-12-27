mod cli;
mod config;
mod engine;
mod ui;
use cli::{parse,CliAction,Mode};
use config::Settings;
use engine::{run_benchmark,EngineConfig,hash::{search,HashSearchConfig}};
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
    if settings.mode!=Mode::Default{return Err("file mode is not implemented".into());}
    let charset=settings.charset.as_deref().ok_or_else(||"missing charset".to_owned())?;
    let config=EngineConfig{charset:charset.to_owned(),min_len:settings.min as usize,max_len:settings.max as usize,threads:settings.threads as usize,iteration_limit:settings.iteration_limit};
    let report=run_benchmark(&config).map_err(|e|format!("engine error: {e}"))?;
    if settings.verbose{print!("{}",ui::settings(&settings));}
    print!("{}",ui::benchmark(&report));Ok(())
}
