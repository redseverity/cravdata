use crate::{cli::Mode,config::Settings,engine::BenchmarkReport};
pub fn help(mode:Mode)->String{
    match mode{
        Mode::Hash=>"Cravdata - Offline Hash Search\n\nUsage:\n  cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 6 [--checkpoint state.chk] <target_hash>\n\nAlgorithms: md5, sha1, sha224, sha256, sha384, sha512\n--checkpoint saves progress every 50,000 candidates and resumes automatically when the same file is supplied again.\nHash mode searches the complete configured keyspace by default. --iterations applies only to benchmark mode. The checkpoint is removed after a match or complete keyspace traversal.\n\n".to_owned()+global_options(),
        Mode::File=>"File mode is not implemented.\n".to_owned(),
        Mode::Default=>"Cravdata - CPU Keyspace Benchmark\n\nUsage:\n  cravdata [options]\n\n".to_owned()+global_options(),
    }
}
fn global_options()->&'static str{
    "Options:\n  -m, --min <length>       Minimum candidate length (default: 1; max: 10000)\n  -x, --max <length>       Maximum candidate length (default: 3; max: 10000)\n  -t, --threads <num>      Worker threads (1–256)\n  -c, --charset <str>      Unique symbols (required)\n  -n, --iterations <num>   Maximum benchmark iterations (default: 1000000)\n      --checkpoint <path>  Save and resume hash-search progress\n  -a, --algorithm <name>   Hash algorithm in hash mode\n  -v, --verbose            Show effective configuration\n  -h, --help               Display help\n"
}
pub fn settings(s:&Settings)->String{format!("mode: {}\nmin: {}\nmax: {}\nthreads: {}\ncharset: {}\n",s.mode.as_str(),s.min,s.max,s.threads,s.charset.as_deref().unwrap_or(""))}
pub fn benchmark(r:&BenchmarkReport)->String{format!("Keyspace: {}\nIterations: {}\nWorkers: {}\nElapsed: {:.3} ms\nChecksum: {:#018x}\n",r.keyspace_size,r.iterations,r.workers,r.elapsed_nanos as f64/1_000_000.0,r.checksum)}
