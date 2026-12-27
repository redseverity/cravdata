use crate::{cli::Mode, config::Settings, engine::BenchmarkReport};

pub fn help(mode: Mode) -> String {
    match mode {
        Mode::Hash => "Cravdata - Offline Hash Search\n\nUsage:\n  cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 6 [--checkpoint state.chk] <target_hash>\n\nAlgorithms: md5, sha1, sha224, sha256, sha384, sha512\nHash mode searches the complete configured keyspace by default. Checkpoints are saved every 50,000 candidates and removed after a match or completion.\n\n".to_owned() + hash_options(),
        Mode::File => "Cravdata - Offline Archive Password Recovery\n\nUsage:\n  cravdata file --charset abc123 --min 1 --max 6 --threads 4 [--checkpoint file.state] <archive_path>\n\nArchive formats and encryption methods are provided by libarchive; support depends on its build.\nUse only archives you own or are authorized to recover.\n\n".to_owned() + file_options(),
        Mode::Pdf => "Cravdata - PDF Password Recovery\n\nUsage:\n  cravdata pdf --charset abc123 --min 1 --max 6 --threads 4 [--checkpoint file.state] <pdf_path>\n\nPDF password validation is provided by qpdf. Install qpdf and ensure it is available in PATH.\nUse only PDF files you own or are authorized to recover.\n\n".to_owned() + file_options(),
        Mode::Default => "Cravdata - CPU Keyspace Benchmark\n\nUsage:\n  cravdata [options]\n\n".to_owned() + default_options(),
    }
}

fn default_options() -> &'static str {
    "Options:\n  -m, --min <length>       Minimum candidate length (default: 1; max: 10000)\n  -x, --max <length>       Maximum candidate length (default: 3; max: 10000)\n  -t, --threads <num>      Worker threads (1–256)\n  -c, --charset <str>      Unique symbols (required)\n  -n, --iterations <num>   Maximum benchmark iterations (default: 1000000)\n  -v, --verbose            Show effective configuration\n  -h, --help               Display help\n"
}
fn hash_options() -> &'static str {
    "Options:\n  -m, --min <length>       Minimum candidate length (default: 1; max: 10000)\n  -x, --max <length>       Maximum candidate length (default: 3; max: 10000)\n  -t, --threads <num>      Worker threads (1–256)\n  -c, --charset <str>      Unique symbols (required)\n      --checkpoint <path>  Save and resume hash-search progress\n  -a, --algorithm <name>   md5, sha1, sha224, sha256, sha384 or sha512\n  -h, --help               Display help\n"
}
fn file_options() -> &'static str {
    "Options:\n  -m, --min <length>       Minimum candidate length (default: 1; max: 10000)\n  -x, --max <length>       Maximum candidate length (default: 3; max: 10000)\n  -t, --threads <num>      Worker threads (1–256)\n  -c, --charset <str>      Unique symbols (required)\n      --checkpoint <path>  Save and resume search progress\n  -h, --help               Display help\n"
}

pub fn settings(s: &Settings) -> String {
    format!("mode: {}\nmin: {}\nmax: {}\nthreads: {}\ncharset: {}\n", s.mode.as_str(), s.min, s.max, s.threads, s.charset.as_deref().unwrap_or(""))
}
pub fn benchmark(r: &BenchmarkReport) -> String {
    format!("Keyspace: {}\nIterations: {}\nWorkers: {}\nElapsed: {:.3} ms\nChecksum: {:#018x}\n", r.keyspace_size, r.iterations, r.workers, r.elapsed_nanos as f64 / 1_000_000.0, r.checksum)
}
