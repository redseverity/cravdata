# Roadmap

## Implemented

- Rust CLI with benchmark, `hash`, and unified `file` modes.
- Shared candidate-space model and bounded parallel executor for hash and file validators.
- MD5, SHA-1, SHA-224, SHA-256, SHA-384, and SHA-512 direct digest verification.
- PBKDF2-HMAC-SHA1, PBKDF2-HMAC-SHA256, and PBKDF2-HMAC-SHA512 with explicit salt and iteration parameters.
- bcrypt, scrypt, and Argon2 encoded password-hash verification with bounded cost parameters.
- libarchive encrypted ZIP/archive validation, unrar RAR validation, native sevenz-rust 7z validation, and native qpdf PDF validation.
- Optional Office validation through msoffcrypto-tool.
- Format signature detection and fail-closed rejection of unsupported, unreadable, or unencrypted inputs.
- Bounded 120-second execution time for external PDF, 7z, and Office validators; timeouts abort the batch and preserve the checkpoint.
- Reusable candidate buffers, streaming archive reads, and per-mode throughput reporting.
- Versioned SHA-256-checksummed checkpoints, content fingerprints, atomic writes, sidecar locks, and resume validation.
- `--version`, `--quiet`, `--verbose`, `--json`, and `--report-json`.
- Unit/integration tests and GitHub Actions quality workflow.

## Next improvements

1. Benchmark the persistent Office worker implementation and replace per-candidate unrar process startup with an in-process or persistent backend where practical.
2. Expand fixture-backed compatibility tests for additional RAR versions and encryption variants across supported distributions.
3. Add optional Office integration fixtures covering the encryption schemes supported by msoffcrypto-tool.
4. Add graceful cancellation so SIGINT can finish the active batch and persist progress immediately.
5. Add structured tracing and benchmark baselines for candidate decoding, digest throughput, archive validation, and external validators.
6. Evaluate additional hash formats only with explicit salt/parameter parsing and test vectors.

## Deliberate constraints

- New file formats must be added as internal validators behind `file`, never as new CLI subcommands.
- Do not advertise a format or encryption mode without a reproducible fixture test or a clearly stated native-backend dependency.
- Do not log candidate passwords or include them in saved report files.
