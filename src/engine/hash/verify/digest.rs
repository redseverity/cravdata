use digest::Digest;

pub(crate) fn digest_length(algorithm: &str) -> Option<usize> {
    Some(match algorithm {
        "md5" => 16,
        "sha1" | "pbkdf2-sha1" => 20,
        "sha224" => 28,
        "sha256" | "pbkdf2-sha256" => 32,
        "sha384" => 48,
        "sha512" | "pbkdf2-sha512" => 64,
        _ => return None,
    })
}
pub(super) fn verify(algorithm: &str, data: &[u8], target: &[u8]) -> bool {
    match algorithm {
        "md5" => md5::Md5::digest(data).as_slice() == target,
        "sha1" => sha1::Sha1::digest(data).as_slice() == target,
        "sha224" => sha2::Sha224::digest(data).as_slice() == target,
        "sha256" => sha2::Sha256::digest(data).as_slice() == target,
        "sha384" => sha2::Sha384::digest(data).as_slice() == target,
        "sha512" => sha2::Sha512::digest(data).as_slice() == target,
        _ => false,
    }
}
