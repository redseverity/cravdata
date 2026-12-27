use std::process::Command;
fn cravdata(args:&[&str])->std::process::Output{
    Command::new(env!("CARGO_BIN_EXE_cravdata")).args(args).output().expect("binary should run")
}
#[test] fn help_is_available_without_configuration(){
    let o=cravdata(&["--help"]); assert!(o.status.success()); assert!(String::from_utf8_lossy(&o.stdout).contains("Options"));
}
#[test] fn valid_default_configuration_runs_benchmark(){
    let o=cravdata(&["--charset","abc","--max","3","--iterations","1000","--verbose"]);
    assert!(o.status.success()); let s=String::from_utf8_lossy(&o.stdout);
    assert!(s.contains("Keyspace")); assert!(s.contains("Iterations")); assert!(s.contains("Checksum"));
}
#[test] fn hash_mode_finds_known_sha256_candidate(){
    let o=cravdata(&["hash","--algorithm","sha256","--charset","abc","--min","3","--max","3","--threads","2","ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"]);
    assert!(o.status.success()); assert!(String::from_utf8_lossy(&o.stdout).contains("[MATCH] Candidate found: abc"));
}
#[test] fn file_mode_requires_an_existing_archive(){
    let o=cravdata(&["file","--charset","abc","sample.dat"]); assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("does not exist"));
}
#[test] fn invalid_configuration_is_rejected(){
    assert!(!cravdata(&["--verbose"]).status.success());
    assert!(!cravdata(&["--min","9","--max","2","--charset","abc"]).status.success());
    assert!(!cravdata(&["--char","abc"]).status.success());
}
