use crate::{cli::Mode, config::Settings};
pub fn help(mode: Mode) -> String {
    match mode {
        Mode::Hash => format!("Cravdata - Hash Cracking Mode\n\nUsage:\n  cravdata hash [options] <target_hash>\n\nHash Options:\n  -1, --md5               Assume the target hash is MD5\n\n{}", global_options("length")),
        Mode::File => format!("Cravdata - File Cracking Mode\n\nUsage:\n  cravdata file [options] <target_file>\n\n{}", global_options("length")),
        Mode::Default => format!("Cravdata is a CPU-bound generative brute-force tool.\n\nUsage:\n  cravdata [options]              (Runs in default generation mode)\n  cravdata <command> [options]    (Runs in a specific mode)\n\nCommands:\n  hash                    Perform hash analysis\n  file                    Perform file analysis\n\n{}Note:\n  If no command is specified, Cravdata uses default generation mode.\n  Use \"cravdata [command] --help\" for more information about a specific mode.", global_options("length/path length")),
    }
}
fn global_options(value: &str) -> String {
    format!("Global Options:\n  -m, --min <{value}>      Minimum password/path length (default: 1)\n  -x, --max <{value}>      Maximum password/path length (default: 3)\n  -t, --threads <num>     Number of CPU threads to use (default: 1)\n  -c, --charset <str>     Charset to use in generation\n  -v, --verbose           Enable verbose output\n  -h, --help              Display this help menu\n\nFor more information, bugs, and updates visit:\n  https://github.com/redseverity/cravdata\n")
}
pub fn settings(s: &Settings) -> String {
    let mut out = String::from("── Current Settings ────────\n");
    let target = match s.mode { Mode::Hash => s.hash.target_hash.as_deref(), Mode::File => s.file.target_file.as_deref(), Mode::Default => None };
    push(&mut out, "mode", s.mode.as_str(), false);
    if s.mode != Mode::Default {
        push(&mut out, if s.mode == Mode::Hash { "target_hash" } else { "target_file" }, target.unwrap_or(""), true);
    }
    out.push_str(&format!("   {:<13} {}\n", "min", s.min));
    out.push_str(&format!("   {:<13} {}\n", "max", s.max));
    out.push_str(&format!("   {:<13} {}\n", "threads", s.threads));
    push(&mut out, "charset", s.charset.as_deref().unwrap_or(""), true);
    if s.verbose { out.push_str(&format!("   {:<13} true\n", "verbose")); }
    if s.mode == Mode::Hash && s.hash.md5 { out.push_str(&format!("   {:<13} true\n", "md5")); }
    out.push_str("────────────────────────────\n\n");
    out
}
fn push(out: &mut String, key: &str, value: &str, quoted: bool) {
    if quoted { out.push_str(&format!("   {key:<13} \"{value}\"\n")); }
    else { out.push_str(&format!("   {key:<13} {value}\n")); }
}
