use password_hash::{PasswordHash, PasswordVerifier};

pub(super) fn verify(
    algorithm: &str,
    data: &[u8],
    encoded_target: &str,
    parsed: Option<&PasswordHash<'_>>,
) -> bool {
    match algorithm {
        "bcrypt" => std::str::from_utf8(data)
            .ok()
            .is_some_and(|password| bcrypt::verify(password, encoded_target).unwrap_or(false)),
        "scrypt" => parsed.is_some_and(|hash| scrypt::Scrypt.verify_password(data, hash).is_ok()),
        "argon2" => parsed.is_some_and(|hash| {
            argon2::Argon2::default()
                .verify_password(data, hash)
                .is_ok()
        }),
        _ => false,
    }
}
