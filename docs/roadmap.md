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
- Configurable per-validator timeouts for RAR, Office, PDF, 7z, and libarchive; native validators use isolated workers with OS address-space limits and parent-side timeouts.
- Input-size, archive-entry-count, per-entry expansion, aggregate expansion, and Office output ceilings to reduce archive-bomb and disk-exhaustion risk.
- OS-backed exclusive checkpoint locks that release automatically after process exit, avoiding stale PID files and PID-reuse ambiguity.
- Bounded RAR preflight and validation processes, plus automatic restart of a crashed persistent Office worker.
- Reusable candidate buffers, streaming archive reads, and per-mode throughput reporting.
- Versioned SHA-256-checksummed checkpoints, content fingerprints, atomic writes, sidecar locks, and resume validation.
- `--version`, `--quiet`, `--verbose`, `--json`, and `--report-json`.
- Unit/integration tests and GitHub Actions quality workflow.

## Next improvements

1. Expand fixture-backed compatibility tests for additional RAR versions and encryption variants across supported distributions.
2. Add optional Office integration fixtures covering more encryption schemes supported by msoffcrypto-tool.
3. Collect benchmark baselines across CPU architectures, operating systems, and supported native-library versions; the reproducible harness is now available.
4. Add independent Argon2 PHC vectors across all variants and versions, and broaden bcrypt edge-case coverage.
5. Add structured tracing for worker lifecycle, timeout, resource-limit, and checkpoint-recovery events without logging candidate passwords.

## Deliberate constraints

- New file formats must be added as internal validators behind `file`, never as new CLI subcommands.
- Do not advertise a format or encryption mode without a reproducible fixture test or a clearly stated native-backend dependency.
- Do not log candidate passwords or include them in saved report files.
