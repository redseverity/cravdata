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
fn valid_default_configuration_succeeds() {
    let output = cravdata(&["--charset", "abc", "--verbose"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("charset"));
}

#[test]
fn hash_mode_requires_target_and_charset() {
    assert!(!cravdata(&["hash", "--charset", "abc"]).status.success());
    assert!(!cravdata(&["hash", "digest"]).status.success());
}

#[test]
fn invalid_configuration_is_rejected() {
    assert!(!cravdata(&["--verbose"]).status.success());
    assert!(!cravdata(&["--min", "9", "--max", "2", "--charset", "abc"]).status.success());
    assert!(!cravdata(&["--char", "abc"]).status.success());
}
