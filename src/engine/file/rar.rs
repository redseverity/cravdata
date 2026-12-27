use super::{FileFormat, FileSearchError, wait_with_timeout_for};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

fn ensure_tool(program: &str, args: &[&str], message: &str) -> Result<(), FileSearchError> {
    let available = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let available = match available {
        Ok(child) => wait_with_timeout_for(
            child,
            program,
            Duration::from_secs(crate::limits::VALIDATOR_TIMEOUT_SECS),
        )
        .map_err(FileSearchError::Invalid)?,
        Err(_) => return Err(FileSearchError::Invalid(message.into())),
    };
    if available.status.success() {
        Ok(())
    } else {
        Err(FileSearchError::Invalid(message.into()))
    }
}

pub(super) fn detect(
    path: &Path,
    limits: &crate::config::ResourceLimits,
) -> Result<FileFormat, FileSearchError> {
    ensure_tool(
        "unrar",
        &[],
        "RAR validation requires the unrar command-line backend in PATH",
    )?;
    let memory_limit = limits.memory_budget_mib.saturating_mul(1024 * 1024);
    let child = Command::new("prlimit")
        .arg(format!("--as={memory_limit}"))
        .arg("--")
        .arg("unrar")
        .args(["t", "-idq", "-p-"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(FileSearchError::Io)?;
    let output = wait_with_timeout_for(
        child,
        "unrar archive inspection",
        Duration::from_secs(limits.validator_timeout_secs),
    )
    .map_err(FileSearchError::Invalid)?;
    match output.status.code() {
        Some(11) => Ok(FileFormat::Rar),
        Some(0) => Err(FileSearchError::Invalid(
            "RAR archive is not encrypted; no password recovery is necessary".into(),
        )),
        _ => Err(FileSearchError::Invalid(
            "unrar could not inspect this RAR archive or its encryption method is unsupported"
                .into(),
        )),
    }
}

pub(super) fn verify(
    path: &Path,
    password: &str,
    limits: &crate::config::ResourceLimits,
) -> Result<bool, String> {
    let memory_limit = limits.memory_budget_mib.saturating_mul(1024 * 1024);
    let mut child = Command::new("prlimit")
        .arg(format!("--as={memory_limit}"))
        .arg("--")
        .arg("unrar")
        .args(["t", "-idq", "-p"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            format!("could not start unrar while validating a RAR password: {error}")
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(error) = stdin
            .write_all(password.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "could not send password to unrar through stdin: {error}"
            ));
        }
    }
    let output = wait_with_timeout_for(
        child,
        "unrar validator",
        Duration::from_secs(limits.validator_timeout_secs),
    )?;
    Ok(output.status.success())
}
