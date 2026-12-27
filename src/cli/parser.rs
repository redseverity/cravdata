use std::iter::Peekable;

use crate::config::Settings;

use super::Mode;

#[derive(Debug, PartialEq, Eq)]
pub enum CliAction {
    Help(Mode),
    Run(Settings),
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
        Some(value) if !value.starts_with('-') => {
            return Err(format!("[!] Error: Unknown subcommand '{value}'.\n\n{}", usage()));
        }
        _ => Mode::Default,
    };
    let mut settings = Settings::default();
    let mut positional: Option<String> = None;
    let mut options_done = false;

    while let Some(token) = args.next() {
        if options_done {
            return Err(unexpected(&token));
        }
        if token == "--" {
            if let Some(value) = args.next() {
                positional = Some(value);
                if let Some(extra) = args.next() {
                    return Err(unexpected(&extra));
                }
            }
            break;
        }
        if !token.starts_with('-') || token == "-" {
            positional = Some(token);
            options_done = true;
            continue;
        }
        let (flag, inline_value) = split_option(&token);
        match flag.as_str() {
            "-h" | "--help" if inline_value.is_none() => return Ok(CliAction::Help(mode)),
            "-v" | "--verbose" if inline_value.is_none() => settings.verbose = true,
            "-1" | "--md5" if inline_value.is_none() => settings.hash.md5 = true,
            "-m" | "--min" => settings.min = parse_integer(&mut args, inline_value, &flag, 1, 1000)?,
            "-x" | "--max" => settings.max = parse_integer(&mut args, inline_value, &flag, 1, 1000)?,
            "-t" | "--threads" => settings.threads = parse_integer(&mut args, inline_value, &flag, 1, 256)?,
            "-c" | "--charset" => settings.charset = Some(parse_string(&mut args, inline_value, &flag)?),
            "-n" | "--iterations" => settings.iteration_limit = parse_unsigned(&mut args, inline_value, &flag)?,
            _ => return Err(format!("[!] Unrecognized option '{token}'.\n\n{}", usage())),
        }
    }

    match mode {
        Mode::Default => {
            if let Some(value) = positional {
                return Err(unexpected(&value));
            }
        }
        Mode::Hash => {
            settings.hash.target_hash = Some(positional.ok_or_else(|| {
                format!("[!] Missing required argument: <target_hash>.\n\n{}", usage())
            })?);
        }
        Mode::File => {
            settings.file.target_file = Some(positional.ok_or_else(|| {
                format!("[!] Missing required argument: <target_file>.\n\n{}", usage())
            })?);
        }
    }
    if settings.hash.md5 && mode != Mode::Hash {
        return Err(format!("[!] Option '--md5 / -1' is only valid in 'hash' mode.\n\n{}", usage()));
    }
    settings.mode = mode;
    Ok(CliAction::Run(settings))
}

fn split_option(token: &str) -> (String, Option<String>) {
    match token.split_once('=') {
        Some((name, value)) if name.starts_with("--") => (name.to_owned(), Some(value.to_owned())),
        _ => (token.to_owned(), None),
    }
}

fn parse_integer<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
    min: i32,
    max: i32,
) -> Result<i32, String> {
    let raw = take_value(args, inline, flag)?;
    let value = raw.parse::<i32>().map_err(|_| {
        format!("[!] Invalid numeric argument '{raw}' for option '{flag}'.\n\n{}", usage())
    })?;
    if !(min..=max).contains(&value) {
        return Err(format!(
            "[!] Option '{flag}' argument ({value}) is out of range ({min}-{max}).\n\n{}",
            usage()
        ));
    }
    Ok(value)
}

fn parse_unsigned<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<u64, String> {
    let raw = take_value(args, inline, flag)?;
    let value = raw.parse::<u64>().map_err(|_| {
        format!("[!] Invalid unsigned integer '{raw}' for option '{flag}'.\n\n{}", usage())
    })?;
    if value == 0 {
        return Err(format!("[!] Option '{flag}' must be greater than zero."));
    }
    Ok(value)
}

fn parse_string<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<String, String> {
    let value = take_value(args, inline, flag)?;
    if value.is_empty() {
        return Err(format!("[!] Option '{flag}' argument cannot be empty.\n\n{}", usage()));
    }
    Ok(value)
}

fn take_value<I: Iterator<Item = String>>(
    args: &mut Peekable<I>,
    inline: Option<String>,
    flag: &str,
) -> Result<String, String> {
    match inline {
        Some(value) => Ok(value),
        None => args.next().filter(|value| !value.starts_with('-')).ok_or_else(|| {
            format!("[!] Option '{flag}' requires an argument.\n\n{}", usage())
        }),
    }
}

fn unexpected(value: &str) -> String {
    format!("[!] Unexpected extra argument '{value}'.\n\n{}", usage())
}

fn usage() -> &'static str {
    "Try 'cravdata --help' for more information."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_configuration() {
        let CliAction::Run(settings) = parse(["--charset", "abc"]).unwrap() else { panic!() };
        assert_eq!(settings.charset.as_deref(), Some("abc"));
        assert_eq!((settings.min, settings.max), (1, 3));
    }

    #[test]
    fn parses_hash_target_and_md5() {
        let CliAction::Run(settings) = parse(["hash", "--md5", "--charset=abc", "digest"]).unwrap() else { panic!() };
        assert_eq!(settings.hash.target_hash.as_deref(), Some("digest"));
        assert!(settings.hash.md5);
    }

    #[test]
    fn parses_iteration_limit() {
        let CliAction::Run(settings) = parse(["--charset", "abc", "--iterations=500"]).unwrap() else { panic!() };
        assert_eq!(settings.iteration_limit, 500);
    }

    #[test]
    fn rejects_abbreviations_and_invalid_values() {
        assert!(parse(["--char", "abc"]).is_err());
        assert!(parse(["--threads", "257", "--charset", "abc"]).is_err());
        assert!(parse(["--iterations", "0", "--charset", "abc"]).is_err());
        let CliAction::Run(settings) = parse(["--verbose"]).unwrap() else { panic!() };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn rejects_md5_outside_hash_mode() {
        assert!(parse(["--md5", "--charset", "abc"]).is_err());
    }
}
