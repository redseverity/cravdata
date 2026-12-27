fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("__internal-file-worker") {
        return cravdata::worker_protocol::run();
    }
    cravdata::app::run()
}
