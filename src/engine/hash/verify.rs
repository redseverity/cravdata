mod digest;
mod encoded;
mod pbkdf2;

pub(super) use digest::digest_length;

pub(super) fn verify_candidate(
    algorithm: &str,
    data: &[u8],
    target: &[u8],
    encoded_target: &str,
    parsed: Option<&password_hash::PasswordHash<'_>>,
    salt: Option<&[u8]>,
    rounds: Option<u32>,
) -> bool {
    match algorithm {
        "bcrypt" | "scrypt" | "argon2" => encoded::verify(algorithm, data, encoded_target, parsed),
        "pbkdf2-sha1" | "pbkdf2-sha256" | "pbkdf2-sha512" => {
            pbkdf2::verify(algorithm, data, target, salt, rounds)
        }
        _ => digest::verify(algorithm, data, target),
    }
}

pub(super) fn decode_hex(value: &str) -> Option<Vec<u8>> {
    if value.len() % 2 != 0 {
        return None;
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let text = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(text, 16).ok()
        })
        .collect()
}
