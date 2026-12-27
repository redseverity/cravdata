# Development

## Prerequisites

- Rust stable with `rustfmt` and `clippy` components.
- util-linux `prlimit` for per-worker address-space enforcement.
- libarchive development headers, ACL/BLAKE2/Zstandard/LZ4/XML/SSL/compression development libraries, and clang/libclang for the bundled `libarchive2` binding.
- qpdf and Ghostscript for PDF integration tests; qpdf is built from the vendored qpdf-sys sources.
- 7-Zip for encrypted ZIP/7z fixture generation, and `unrar` for RAR validation when RAR5 support is available.
- Optional Python test dependency from `requirements-optional.txt` for the Office validator.
- LibreOffice Calc and `python3-uno` to run the encrypted Office integration fixture (the test skips when unavailable).

## Local checks

```bash
cargo fmt --all
cargo test --locked --all-targets
cargo build --locked --release --bins
cargo clippy --locked --all-targets --all-features -- -D warnings
```

On systems where native libraries are installed under a nonstandard prefix, set `CMAKE_PREFIX_PATH`, `CMAKE_INCLUDE_PATH`, `CMAKE_LIBRARY_PATH`, `LIBRARY_PATH`, and `PKG_CONFIG_PATH` to include that prefix when building. On Linux, the build script also adds the BLAKE2 link dependency when `pkg-config` detects `libb2`; install `libb2-dev` on Debian/Kali.

## Adding a file validator

1. Add an internal format identifier and signature detection in `engine::file`.
2. Implement a validator with a clear preflight check that distinguishes encrypted, unencrypted, malformed, and unsupported inputs.
3. Ensure the password is passed through a private stdin/binary pipe or an in-process API, never command-line arguments.
4. Add fixture-backed tests for correct and incorrect passwords and the relevant encryption variants.
5. Keep the validator behind the existing `file` command and shared candidate executor.
6. Document optional runtime dependencies and native build limitations accurately.

## Checkpoint compatibility

The checkpoint format is versioned. Any incompatible schema change must increment its version and include migration/rejection tests. Do not weaken checksum, target fingerprint, or OS-backed advisory locking to preserve old checkpoint files. Lock files are persistent sidecars; never unlink a lock file after releasing it, because another process may already hold the same inode.

## Reproducible performance benchmarks

Compile the benchmark harness with cargo bench --locked --bench throughput --no-run, then run cargo bench --locked --bench throughput for per-algorithm candidate throughput (MD5, SHA-1/SHA-2, PBKDF2, bcrypt, scrypt, and Argon2). The harness uses a fixed abc keyspace and deliberately unreachable targets so each algorithm validates the same number of candidates.

File validators are measured against an existing encrypted fixture with its known password:
cargo bench --locked --bench throughput -- --file PATH PASSWORD ITERATIONS.
Run one fixture per format/backend (ZIP/libarchive, RAR/unrar, 7z, PDF/qpdf, and Office/msoffcrypto-tool). Record OS release, CPU, RAM, dependency versions, fixture size, validator settings, and iteration count when comparing results. The harness reports raw elapsed time and validations per second; do not compare runs with different fixtures or resource ceilings.
