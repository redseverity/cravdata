use std::{
    fs,
    process::{Command, Output, Stdio},
};

fn cravdata(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cravdata"))
        .args(args)
        .output()
        .expect("binary should run")
}

#[test]
fn help_and_version_are_available_without_configuration() {
    let help = cravdata(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--report-json"));
    let version = cravdata(&["--version"]);
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn valid_default_configuration_runs_benchmark() {
    let output = cravdata(&[
        "--charset",
        "abc",
        "--max",
        "3",
        "--iterations",
        "1000",
        "--verbose",
    ]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Keyspace"));
    assert!(text.contains("Iterations"));
    assert!(text.contains("Checksum"));
}

#[test]
fn hash_mode_finds_known_sha256_candidate() {
    let output = cravdata(&[
        "hash",
        "--algorithm",
        "sha256",
        "--charset",
        "abc",
        "--min",
        "3",
        "--max",
        "3",
        "--threads",
        "2",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("[MATCH] Candidate found: abc"));
}

#[test]
fn json_report_is_machine_readable_and_does_not_store_passwords() {
    let output = cravdata(&[
        "hash",
        "--algorithm",
        "sha256",
        "--charset",
        "abc",
        "--min",
        "3",
        "--max",
        "3",
        "--json",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("{\"mode\":\"hash\""));
    assert!(text.contains("\"password\":\"abc\""));

    let path = std::env::temp_dir().join(format!("cravdata-report-{}.json", std::process::id()));
    let path_text = path.to_string_lossy().into_owned();
    let output = cravdata(&[
        "hash",
        "--algorithm",
        "sha256",
        "--charset",
        "abc",
        "--min",
        "3",
        "--max",
        "3",
        "--report-json",
        &path_text,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ]);
    assert!(output.status.success());
    let report = fs::read_to_string(&path).unwrap();
    assert!(report.contains("\"password_found\":true"));
    assert!(!report.contains("abc"));
    let _ = fs::remove_file(path);
}

#[test]
fn no_match_returns_a_distinct_exit_code() {
    let output = cravdata(&[
        "hash",
        "--algorithm",
        "sha256",
        "--charset",
        "ab",
        "--min",
        "1",
        "--max",
        "1",
        "--quiet",
        &"00".repeat(32),
    ]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn file_mode_requires_an_existing_target_file() {
    let output = cravdata(&["file", "--charset", "abc", "sample.dat"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("does not exist"));
}

#[test]
fn pdf_is_not_a_separate_subcommand() {
    let output = cravdata(&["pdf", "--help"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown subcommand"));
}

#[test]
fn invalid_configuration_is_rejected() {
    assert!(!cravdata(&["--verbose"]).status.success());
    assert!(
        !cravdata(&["--min", "9", "--max", "2", "--charset", "abc"])
            .status
            .success()
    );
    assert!(!cravdata(&["--char", "abc"]).status.success());
}

#[test]
fn encrypted_zip_variants_are_supported_by_file_mode() {
    if Command::new("7z").arg("i").output().is_err() {
        return;
    }
    let directory = std::env::temp_dir().join(format!("cravdata-zip-test-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("plain.txt"), b"cravdata integration fixture").unwrap();
    for method in ["ZipCrypto", "AES256"] {
        let name = format!("encrypted-{method}.zip");
        let created = Command::new("7z")
            .current_dir(&directory)
            .args([
                "a",
                "-tzip",
                &format!("-mem={method}"),
                "-pab23",
                &name,
                "plain.txt",
            ])
            .output()
            .unwrap();
        assert!(
            created.status.success(),
            "{}",
            String::from_utf8_lossy(&created.stderr)
        );
        let archive_path = directory.join(name).to_string_lossy().into_owned();
        let output = cravdata(&[
            "file",
            "--charset",
            "ab23",
            "--min",
            "4",
            "--max",
            "4",
            "--threads",
            "2",
            "--quiet",
            &archive_path,
        ]);
        assert!(
            output.status.success(),
            "{method}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("ab23"),
            "{method}"
        );
    }
    let plain_archive = Command::new("7z")
        .current_dir(&directory)
        .args(["a", "-tzip", "plain.zip", "plain.txt"])
        .output()
        .unwrap();
    assert!(plain_archive.status.success());
    let plain_path = directory.join("plain.zip").to_string_lossy().into_owned();
    let rejected = cravdata(&[
        "file",
        "--charset",
        "ab",
        "--min",
        "1",
        "--max",
        "2",
        "--quiet",
        &plain_path,
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("not encrypted"));
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn encrypted_rar_fixtures_are_supported_when_unrar_has_rar5_support() {
    let fixtures = [
        include_bytes!("fixtures/rar/encrypted-rar5-data.rar").as_slice(),
        include_bytes!("fixtures/rar/encrypted-rar5-headers.rar").as_slice(),
    ];
    assert!(
        Command::new("unrar").output().is_ok(),
        "the CI environment must install the unrar backend so RAR fixtures are never silently skipped"
    );
    let directory = std::env::temp_dir().join(format!("cravdata-rar-test-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    for (index, fixture) in fixtures.iter().enumerate() {
        let archive = directory.join(format!("fixture-{index}.rar"));
        fs::write(&archive, fixture).unwrap();
        let capability = Command::new("unrar")
            .args(["t", "-idq", "-p-"])
            .arg(&archive)
            .output()
            .unwrap();
        assert_eq!(
            capability.status.code(),
            Some(11),
            "installed unrar must support the encrypted RAR5 fixture"
        );
        let archive_path = archive.to_string_lossy().into_owned();
        let output = cravdata(&[
            "file",
            "--charset",
            "ab23",
            "--min",
            "4",
            "--max",
            "4",
            "--threads",
            "1",
            "--quiet",
            &archive_path,
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("ab23"));
    }
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn encrypted_pdf_is_supported_by_file_mode() {
    if Command::new("qpdf").arg("--version").output().is_err()
        || Command::new("gs").arg("--version").output().is_err()
    {
        return;
    }
    let directory = std::env::temp_dir().join(format!("cravdata-pdf-test-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let plain = directory.join("plain.pdf");
    let encrypted = directory.join("encrypted.pdf");
    let generated = Command::new("gs")
        .current_dir(&directory)
        .args([
            "-q",
            "-dBATCH",
            "-dNOPAUSE",
            "-sDEVICE=pdfwrite",
            "-sOutputFile=plain.pdf",
            "-c",
            "0 0 moveto (cravdata test) show showpage",
        ])
        .output()
        .unwrap();
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let encrypted_text = encrypted.to_string_lossy().into_owned();
    let plain_text = plain.to_string_lossy().into_owned();
    let unencrypted = cravdata(&[
        "file",
        "--charset",
        "ab",
        "--min",
        "1",
        "--max",
        "2",
        "--quiet",
        &plain_text,
    ]);
    assert!(!unencrypted.status.success());
    assert!(String::from_utf8_lossy(&unencrypted.stderr).contains("not encrypted"));
    let protected = Command::new("qpdf")
        .args([
            "--encrypt",
            "ab23",
            "ownerpass",
            "256",
            "--",
            &plain_text,
            &encrypted_text,
        ])
        .output()
        .unwrap();
    assert!(
        protected.status.success(),
        "{}",
        String::from_utf8_lossy(&protected.stderr)
    );
    let output = cravdata(&[
        "file",
        "--charset",
        "ab23",
        "--min",
        "4",
        "--max",
        "4",
        "--threads",
        "2",
        "--quiet",
        &encrypted_text,
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("ab23"));
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn encoded_bcrypt_scrypt_and_argon2_hashes_are_supported_by_cli() {
    use password_hash::{PasswordHasher, SaltString};
    let salt = SaltString::from_b64("c2FsdHNhbHQ").unwrap();
    let bcrypt_hash = bcrypt::hash("aaa", 4).unwrap();
    let scrypt_hash = scrypt::Scrypt
        .hash_password_customized(
            b"aaa",
            None,
            None,
            scrypt::Params::new(10, 1, 1, 32).unwrap(),
            &salt,
        )
        .unwrap()
        .to_string();
    let argon2 = argon2::Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(8, 1, 1, None).unwrap(),
    );
    let argon2_hash = argon2.hash_password(b"aaa", &salt).unwrap().to_string();
    for (algorithm, target) in [
        ("bcrypt", bcrypt_hash),
        ("scrypt", scrypt_hash),
        ("argon2", argon2_hash),
    ] {
        let output = cravdata(&[
            "hash",
            "--algorithm",
            algorithm,
            "--charset",
            "a",
            "--min",
            "3",
            "--max",
            "3",
            "--quiet",
            &target,
        ]);
        assert!(
            output.status.success(),
            "{algorithm}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("aaa"),
            "{algorithm}"
        );
    }
}

#[test]
fn pbkdf2_sha256_hash_mode_uses_explicit_salt_and_rounds() {
    let output = cravdata(&[
        "hash",
        "--algorithm",
        "pbkdf2-sha256",
        "--salt",
        "73616c74",
        "--rounds",
        "1",
        "--charset",
        "pasword",
        "--min",
        "8",
        "--max",
        "8",
        "--quiet",
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("password"));
}

#[test]
fn encrypted_7z_header_uses_the_same_file_command() {
    if !Command::new("7z")
        .arg("i")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return;
    }
    let directory = std::env::temp_dir().join(format!("cravdata-7z-test-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("plain.txt"),
        b"cravdata 7z integration fixture",
    )
    .unwrap();
    let created = Command::new("7z")
        .current_dir(&directory)
        .args([
            "a",
            "-t7z",
            "-pab23",
            "-mhe=on",
            "encrypted.7z",
            "plain.txt",
        ])
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let target = directory
        .join("encrypted.7z")
        .to_string_lossy()
        .into_owned();
    let output = cravdata(&[
        "file",
        "--charset",
        "ab23",
        "--min",
        "4",
        "--max",
        "4",
        "--threads",
        "2",
        "--quiet",
        &target,
    ]);
    assert!(
        output.status.success(),
        "exit={:?}; stdout={}; stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("ab23"));
    let plain = Command::new("7z")
        .current_dir(&directory)
        .args(["a", "-t7z", "plain.7z", "plain.txt"])
        .output()
        .unwrap();
    assert!(plain.status.success());
    let plain_path = directory.join("plain.7z").to_string_lossy().into_owned();
    let rejected = cravdata(&[
        "file",
        "--charset",
        "ab",
        "--min",
        "1",
        "--max",
        "2",
        "--quiet",
        &plain_path,
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("not encrypted"));
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn encrypted_office_document_is_supported_by_file_mode() {
    if !Command::new("libreoffice")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return;
    }
    if !Command::new("/usr/bin/python3")
        .args(["-c", "import uno"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return;
    }
    if !Command::new("python3")
        .args(["-c", "import msoffcrypto"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return;
    }

    let directory =
        std::env::temp_dir().join(format!("cravdata-office-test-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let target = directory.join("protected.xlsx");
    let target_text = target.to_string_lossy().into_owned();
    let port = 20_000 + std::process::id() % 20_000;
    const SCRIPT: &str = r#"
import os, shutil, subprocess, sys, tempfile, time, uno
from com.sun.star.beans import PropertyValue
output = sys.argv[1]
port = int(sys.argv[2])
profile = tempfile.mkdtemp(prefix='cravdata-lo-profile-')
process = subprocess.Popen(['libreoffice', '--headless', f'--accept=socket,host=localhost,port={port};urp;StarOffice.ServiceManager', '--norestore', '--nofirststartwizard', f'-env:UserInstallation=file://{profile}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
def prop(name, value):
    value_object = PropertyValue()
    value_object.Name = name
    value_object.Value = value
    return value_object
try:
    local = uno.getComponentContext()
    resolver = local.ServiceManager.createInstanceWithContext('com.sun.star.bridge.UnoUrlResolver', local)
    context = None
    for _ in range(100):
        try:
            context = resolver.resolve(f'uno:socket,host=localhost,port={port};urp;StarOffice.ComponentContext')
            break
        except Exception:
            time.sleep(0.1)
    if context is None:
        raise RuntimeError('LibreOffice UNO connection failed')
    desktop = context.ServiceManager.createInstanceWithContext('com.sun.star.frame.Desktop', context)
    document = desktop.loadComponentFromURL('private:factory/scalc', '_blank', 0, (prop('Hidden', True),))
    document.Sheets.getByIndex(0).getCellRangeByName('A1').String = 'cravdata fixture'
    document.storeAsURL(uno.systemPathToFileUrl(os.path.abspath(output)), (prop('FilterName', 'Calc MS Excel 2007 XML'), prop('Password', 'ab23'), prop('Overwrite', True)))
    document.close(True)
finally:
    try:
        process.terminate()
        process.wait(timeout=10)
    except Exception:
        process.kill()
    shutil.rmtree(profile, ignore_errors=True)
"#;
    let created = Command::new("/usr/bin/python3")
        .arg("-c")
        .arg(SCRIPT)
        .arg(&target_text)
        .arg(port.to_string())
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let output = cravdata(&[
        "file",
        "--charset",
        "ab23",
        "--min",
        "4",
        "--max",
        "4",
        "--threads",
        "2",
        "--quiet",
        &target_text,
    ]);
    assert!(
        output.status.success(),
        "exit={:?}; stdout={}; stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("ab23"));
    let _ = fs::remove_dir_all(directory);
}

#[cfg(unix)]
#[test]
fn sigint_stops_search_and_preserves_a_resumable_checkpoint() {
    use std::{thread, time::Duration};
    let checkpoint =
        std::env::temp_dir().join(format!("cravdata-interrupt-{}.state", std::process::id()));
    let checkpoint_text = checkpoint.to_string_lossy().into_owned();
    let target = "00".repeat(32);
    let child = Command::new(env!("CARGO_BIN_EXE_cravdata"))
        .args([
            "hash",
            "--algorithm",
            "sha256",
            "--charset",
            "abcdefghijklmnopqrstuvwxyz",
            "--min",
            "1",
            "--max",
            "10",
            "--threads",
            "1",
            "--quiet",
            "--checkpoint",
            &checkpoint_text,
            &target,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(250));
    let signal = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(signal.success(), "SIGINT should be delivered to the child");
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("operation interrupted"));
    assert!(
        checkpoint.exists(),
        "interrupted search must preserve a checkpoint"
    );
    let _ = fs::remove_file(&checkpoint);
    let _ = fs::remove_file(format!("{}.lock", checkpoint.display()));
}
