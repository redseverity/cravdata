pub(super) fn verify(
    algorithm: &str,
    data: &[u8],
    target: &[u8],
    salt: Option<&[u8]>,
    rounds: Option<u32>,
) -> bool {
    let (Some(salt), Some(rounds)) = (salt, rounds) else {
        return false;
    };
    match algorithm {
        "pbkdf2-sha1" => {
            let mut output = [0_u8; 20];
            pbkdf2::pbkdf2_hmac::<sha1::Sha1>(data, salt, rounds, &mut output);
            output.as_slice() == target
        }
        "pbkdf2-sha256" => {
            let mut output = [0_u8; 32];
            pbkdf2::pbkdf2_hmac::<sha2::Sha256>(data, salt, rounds, &mut output);
            output.as_slice() == target
        }
        "pbkdf2-sha512" => {
            let mut output = [0_u8; 64];
            pbkdf2::pbkdf2_hmac::<sha2::Sha512>(data, salt, rounds, &mut output);
            output.as_slice() == target
        }
        _ => false,
    }
}
