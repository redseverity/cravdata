use super::Mode;
use crate::config::Settings;
use std::iter::Peekable;

#[derive(Debug, PartialEq, Eq)]
pub enum CliAction {
    Help(Mode),
    Version,
    Run(Box<Settings>),
}

pub fn parse<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut args = args.into_iter().map(Into::into).peekable();
    let mode = match args.peek().map(String::as_str) {
        Some("hash") => {
            args.next();
            Mode::Hash
        }
        Some("file") => {
            args.next();
            Mode::File
        }
        Some("--version" | "-V") => return Ok(CliAction::Version),
        Some(value) if !value.starts_with('-') => {
            return Err(format!(
                "unknown subcommand '{value}'; use --help for usage"
            ));
        }
        _ => Mode::Default,
    };
    let mut settings = Settings::default();
    let mut positional = None;
    let mut options_done = false;
    while let Some(token) = args.next() {
        if !options_done && token == "--" {
            options_done = true;
            continue;
        }
        if options_done || !token.starts_with('-') || token == "-" {
            if positional.replace(token).is_some() {
                return Err("too many positional arguments".into());
            }
            continue;
        }
        let (flag, inline) = split_option(&token);
        match flag.as_str() {
            "-h" | "--help" if inline.is_none() => return Ok(CliAction::Help(mode)),
            "-V" | "--version" if inline.is_none() => return Ok(CliAction::Version),
            "-v" | "--verbose" if inline.is_none() => settings.verbose = true,
            "-q" | "--quiet" if inline.is_none() => settings.quiet = true,
            "--json" if inline.is_none() => settings.json = true,
            "-m" | "--min" => {
                settings.min = integer(
                    &mut args,
                    inline,
                    &flag,
                    1,
                    crate::limits::MAX_CANDIDATE_LENGTH,
                )?
            }
            "-x" | "--max" => {
                settings.max = integer(
                    &mut args,
                    inline,
                    &flag,
                    1,
                    crate::limits::MAX_CANDIDATE_LENGTH,
                )?
            }
            "-t" | "--threads" => {
                settings.threads = integer(&mut args, inline, &flag, 1, crate::limits::MAX_WORKERS)?
            }
            "-c" | "--charset" => settings.charset = Some(string(&mut args, inline, &flag)?),
            "-n" | "--iterations" if mode == Mode::Default => {
                settings.iteration_limit = unsigned(&mut args, inline, &flag)?
            }
            "--checkpoint" if matches!(mode, Mode::Hash | Mode::File) => {
                settings.checkpoint_path = Some(string(&mut args, inline, &flag)?)
            }
            "--report-json" => settings.report_json = Some(string(&mut args, inline, &flag)?),
            "-a" | "--algorithm" if mode == Mode::Hash => {
                settings.hash.algorithm = string(&mut args, inline, &flag)?.to_ascii_lowercase()
            }
            "--salt" if mode == Mode::Hash => {
                settings.hash.salt = Some(string(&mut args, inline, &flag)?)
            }
            "--rounds" if mode == Mode::Hash => {
                settings.hash.rounds = Some(integer(&mut args, inline, &flag, 1, 10_000_000)?)
            }
            _ => {
                return Err(format!(
                    "unrecognized option '{token}'; use --help for usage"
                ));
            }
        }
    }
    match mode {
        Mode::Default if positional.is_some() => {
            return Err("unexpected positional argument in benchmark mode".into());
        }
        Mode::Hash => settings.hash.target_hash = positional,
        Mode::File => settings.file.target_file = positional,
        Mode::Default => {}
    }
    settings.mode = mode;
    settings.validate()?;
    Ok(CliAction::Run(Box::new(settings)))
}

fn split_option(token: &str) -> (String, Option<String>) {
    match token.split_once('=') {
        Some((name, value)) if name.starts_with("--") => (name.into(), Some(value.into())),
        _ => (token.into(), None),
    }
}
fn take<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<String, String> {
    inline
        .or_else(|| args.next())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("option '{flag}' requires a value"))
}
fn string<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<String, String> {
    take(args, inline, flag)
}
fn integer<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
    min: usize,
    max: usize,
) -> Result<usize, String> {
    let value = take(args, inline, flag)?;
    let number = value
        .parse::<usize>()
        .map_err(|_| format!("invalid integer for {flag}"))?;
    if !(min..=max).contains(&number) {
        return Err(format!("{flag} must be between {min} and {max}"));
    }
    Ok(number)
}
fn unsigned<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<u64, String> {
    let value = take(args, inline, flag)?;
    let number = value
        .parse::<u64>()
        .map_err(|_| format!("invalid integer for {flag}"))?;
    if number == 0 {
        return Err(format!("{flag} must be greater than zero"));
    }
    Ok(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_hash_mode() {
        let CliAction::Run(value) = parse([
            "hash",
            "--algorithm",
            "sha256",
            "--charset",
            "abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(value.mode, Mode::Hash);
    }
    #[test]
    fn parses_file_mode() {
        let CliAction::Run(value) = parse(["file", "--charset", "ab", "sample.zip"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(value.file.target_file.as_deref(), Some("sample.zip"));
    }
    #[test]
    fn supports_version_and_end_of_options() {
        assert_eq!(parse(["--version"]).unwrap(), CliAction::Version);
        let CliAction::Run(value) =
            parse(["file", "--charset", "ab", "--", "-strange-name"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(value.file.target_file.as_deref(), Some("-strange-name"));
    }
    #[test]
    fn rejects_invalid_configuration() {
        assert!(parse(["hash", "--charset", "aa", "00"]).is_err());
        assert!(parse(["--charset", "a\nb"]).is_err());
        assert!(parse(["--charset", "aa"]).is_err());
        assert!(parse(["--threads", "0", "--charset", "ab"]).is_err());
        assert!(parse(["--threads", "65", "--charset", "ab"]).is_err());
    }
    #[test]
    fn parses_pbkdf2_parameters() {
        let target = "00".repeat(32);
        let CliAction::Run(value) = parse([
            "hash",
            "--algorithm",
            "pbkdf2-sha256",
            "--salt",
            "73616c74",
            "--rounds",
            "600000",
            "--charset",
            "abc",
            target.as_str(),
        ])
        .unwrap() else {
            panic!()
        };
        assert_eq!(value.hash.salt.as_deref(), Some("73616c74"));
        assert_eq!(value.hash.rounds, Some(600_000));
        assert!(
            parse([
                "hash",
                "--algorithm",
                "pbkdf2-sha256",
                "--charset",
                "abc",
                target.as_str()
            ])
            .is_err()
        );
    }
    #[test]
    fn rejects_pdf_subcommand() {
        assert!(parse(["pdf", "--charset", "ab", "doc.pdf"]).is_err());
    }
}
