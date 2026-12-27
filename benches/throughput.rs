use cravdata::{
    config::ResourceLimits,
    engine::{
        file::benchmark_validator,
        hash::{HashSearchConfig, search},
    },
};
use password_hash::{PasswordHasher, SaltString};
use sha2::Digest;
use std::{path::Path, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|arg| arg == "--file") {
        if args.len() < 3 {
            return Err(
                "usage: cargo bench --bench throughput -- --file PATH PASSWORD [ITERATIONS]".into(),
            );
        }
        let iterations = args
            .get(3)
            .map(|value| value.parse())
            .transpose()?
            .unwrap_or(100);
        let (format, elapsed) = benchmark_validator(
            Path::new(&args[1]),
            &args[2],
            iterations,
            &ResourceLimits::default(),
        )?;
        println!(
            "file_format={} validations={} elapsed_ms={:.3} validations_per_second={:.2}",
            format.as_str(),
            iterations,
            elapsed as f64 / 1_000_000.0,
            iterations as f64 / (elapsed as f64 / 1_000_000_000.0).max(0.000_001)
        );
        return Ok(());
    }

    let salt = SaltString::from_b64("c2FsdHNhbHQ")?;
    let bcrypt_target = bcrypt::hash("zzz", 4)?;
    let scrypt_target = scrypt::Scrypt
        .hash_password_customized(
            b"zzz",
            None,
            None,
            scrypt::Params::new(10, 1, 1, 32)?,
            &salt,
        )?
        .to_string();
    let argon_params = argon2::Params::new(8, 1, 1, Some(32))
        .map_err(|error| format!("invalid benchmark Argon2 parameters: {error:?}"))?;
    let argon_target = argon2::Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon_params,
    )
    .hash_password(b"zzz", &salt)?
    .to_string();

    let mut cases = vec![
        ("md5", format!("{:x}", md5::Md5::digest(b"zzz")), None, None),
        (
            "sha1",
            format!("{:x}", sha1::Sha1::digest(b"zzz")),
            None,
            None,
        ),
        (
            "sha224",
            format!("{:x}", sha2::Sha224::digest(b"zzz")),
            None,
            None,
        ),
        (
            "sha256",
            format!("{:x}", sha2::Sha256::digest(b"zzz")),
            None,
            None,
        ),
        (
            "sha384",
            format!("{:x}", sha2::Sha384::digest(b"zzz")),
            None,
            None,
        ),
        (
            "sha512",
            format!("{:x}", sha2::Sha512::digest(b"zzz")),
            None,
            None,
        ),
        ("bcrypt", bcrypt_target, None, None),
        ("scrypt", scrypt_target, None, None),
        ("argon2", argon_target, None, None),
    ];
    for (algorithm, target) in [
        ("pbkdf2-sha1", pbkdf2_sha1_target()),
        ("pbkdf2-sha256", pbkdf2_sha256_target()),
        ("pbkdf2-sha512", pbkdf2_sha512_target()),
    ] {
        cases.push((algorithm, target, Some(b"salt".to_vec()), Some(1_000)));
    }

    println!("benchmark=hash_candidates charset=abc min_len=1 max_len=3 workers=1");
    for (algorithm, target, salt, rounds) in cases {
        let config = HashSearchConfig {
            algorithm: algorithm.into(),
            target,
            salt,
            rounds,
            charset: "abc".into(),
            min_len: 1,
            max_len: 3,
            threads: 1,
            checkpoint_path: None,
            quiet: true,
            memory_budget_mib: 256,
        };
        let report = search(&config)?;
        println!(
            "algorithm={} candidates={} elapsed_ms={:.3} candidates_per_second={:.2}",
            algorithm,
            report.tested,
            report.elapsed_nanos as f64 / 1_000_000.0,
            report.tested as f64 / (report.elapsed_nanos as f64 / 1_000_000_000.0).max(0.000_001)
        );
    }
    let started = Instant::now();
    std::hint::black_box(0..1_000_000_u64).for_each(|value| {
        std::hint::black_box(value.wrapping_mul(0x9E3779B97F4A7C15));
    });
    println!(
        "benchmark=candidate_loop iterations=1000000 elapsed_ms={:.3}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}

fn pbkdf2_sha1_target() -> String {
    let mut output = [0_u8; 20];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"zzz", b"salt", 1_000, &mut output);
    hex(&output)
}
fn pbkdf2_sha256_target() -> String {
    let mut output = [0_u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(b"zzz", b"salt", 1_000, &mut output);
    hex(&output)
}
fn pbkdf2_sha512_target() -> String {
    let mut output = [0_u8; 64];
    pbkdf2::pbkdf2_hmac::<sha2::Sha512>(b"zzz", b"salt", 1_000, &mut output);
    hex(&output)
}
fn hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}
