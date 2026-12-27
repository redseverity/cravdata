use std::process::Command;

fn cravdata(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cravdata"))
        .args(args)
        .output()
        .expect("cravdata binary should run")
}

#[test]
fn help_is_available_without_configuration() {
    let output = cravdata(&["--help"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Global Options"));
}

#[test]
fn valid_default_configuration_runs_benchmark() {
    let output = cravdata(&["--charset", "abc", "--max", "3", "--iterations", "1000", "--verbose"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("keyspace_size"));
    assert!(stdout.contains("iterations"));
    assert!(stdout.contains("checksum"));
}

#[test]
fn hash_and_file_modes_are_not_misrepresented_as_implemented() {
    let hash = cravdata(&["hash", "--charset", "abc", "digest"]);
    let file = cravdata(&["file", "--charset", "abc", "sample.dat"]);
    assert!(!hash.status.success());
    assert!(!file.status.success());
    assert!(String::from_utf8_lossy(&hash.stderr).contains("not implemented"));
}

#[test]
fn invalid_configuration_is_rejected() {
    assert!(!cravdata(&["--verbose"]).status.success());
    assert!(!cravdata(&["--min", "9", "--max", "2", "--charset", "abc"]).status.success());
    assert!(!cravdata(&["--char", "abc"]).status.success());
}
