fn main() {
    let result = cravdata::worker_protocol::run();
    std::process::exit(if result == std::process::ExitCode::SUCCESS {
        0
    } else {
        1
    });
}
