use crate::{cli::Mode, config::Settings, engine::BenchmarkReport};

pub fn help(mode: Mode) -> String {
    match mode {
        Mode::Hash => format!(
            "Cravdata - Hash Analysis Mode\n\nUsage:\n  cravdata hash [options] <target_hash>\n\nHash analysis is reserved for a future, separately reviewed module.\n\n{}",
            global_options()
        ),
        Mode::File => format!(
            "Cravdata - File Analysis Mode\n\nUsage:\n  cravdata file [options] <target_file>\n\nFile analysis is reserved for a future, separately reviewed module.\n\n{}",
            global_options()
        ),
        Mode::Default => format!(
            "Cravdata - CPU Keyspace Benchmark\n\nUsage:\n  cravdata [options]\n\nRuns a bounded, deterministic CPU benchmark over the configured keyspace cardinality. It does not emit candidates or verify credentials.\n\n{}",
            global_options()
        ),
    }
}

fn global_options() -> &'static str {
    "Global Options:\n  -m, --min <length>       Minimum length (default: 1)\n  -x, --max <length>       Maximum length (default: 3)\n  -t, --threads <num>      Worker threads (default: 1)\n  -c, --charset <str>      Unique Unicode symbols (required)\n  -n, --iterations <num>   Benchmark work limit (default: 1000000)\n  -v, --verbose            Show effective configuration\n  -h, --help               Display this help menu\n\nFor more information visit:\n  https://github.com/redseverity/cravdata\n"
}

pub fn settings(settings: &Settings) -> String {
    format!(
        "── Current Settings ────────\n   {:<13} {}\n   {:<13} {}\n   {:<13} {}\n   {:<13} {}\n   {:<13} {}\n   {:<13} {}\n────────────────────────────\n",
        "mode",
        settings.mode.as_str(),
        "min",
        settings.min,
        "max",
        settings.max,
        "threads",
        settings.threads,
        "iterations",
        settings.iteration_limit,
        "charset",
        settings.charset.as_deref().unwrap_or("")
    )
}

pub fn benchmark(report: &BenchmarkReport) -> String {
    format!(
        "── Benchmark Results ───────\n   {:<18} {}\n   {:<18} {}\n   {:<18} {}\n   {:<18} {:.3} ms\n   {:<18} {:#018x}\n────────────────────────────\n",
        "keyspace_size",
        report.keyspace_size,
        "iterations",
        report.iterations,
        "workers",
        report.workers,
        "elapsed",
        report.elapsed_nanos as f64 / 1_000_000.0,
        "checksum",
        report.checksum
    )
}
