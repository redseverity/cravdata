# Development

## Requirements

- Rust stable and Cargo (Rust edition 2024; minimum Rust version 1.85).
- A C/C++ build toolchain and CMake for the native libarchive dependency.
- On Kali/Debian, install the system packages listed in the main README, including `libzstd-dev` and `libacl1-dev`.

## Common commands

```bash
cargo build --release
cargo test
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
```

## Conventions

- Prefer `Result` for recoverable failures.
- Use `Option` for optional values.
- Keep argument parsing free of side effects.
- Do not introduce `unsafe` code.
- Cover boundaries, overflow, checkpoint validation, and error paths with tests.
- Do not optimize without a reproducible benchmark.
- Keep synthetic benchmark measurements separate from cryptographic verification throughput.

## Benchmarking

The default benchmark is limited by `--iterations` (1,000,000). To compare worker counts, keep the character set, length range, and iteration limit constant while changing only `--threads`. Run multiple samples and compare median runtime and throughput; do not infer scalability from a single run.

The checksum should remain identical for the same logical configuration regardless of worker count. Elapsed time naturally varies between runs.

## Build profiles

The release profile enables optimization, thin LTO, a single code-generation unit, and symbol stripping. The development profile retains debug information.
