# Roadmap and design decisions

## Completed

- Migrated the CLI and configuration layer from C to Rust.
- Added a custom argument parser and centralized validation.
- Implemented checked `u128` keyspace cardinality calculations.
- Added Unicode character-set validation (non-empty, no duplicate symbols).
- Implemented a deterministic parallel CPU benchmark.
- Added offline candidate search for direct MD5 and SHA-family digests.
- Added encrypted archive password verification through libarchive.
- Added encrypted PDF password verification through qpdf.
- Added configurable character sets, candidate lengths, and worker counts.
- Added atomic checkpoint persistence and resume support for hash and file searches.
- Added unit and integration test coverage.

## Planned improvements

1. Add cooperative cancellation and live progress reporting.
2. Improve benchmark methodology with warm-up, repeated samples, median runtime, and throughput.
3. Measure scaling across worker counts and workload sizes.
4. Add profiling documentation using tools such as `perf` and flamegraphs.
5. Evaluate optimizations only after measuring real bottlenecks.
6. Consider format-specific verifiers for password-protected Office documents.

## Explicit limitations

- Keyspace cardinality is limited to `u128`.
- Hash mode currently supports direct unsalted MD5 and SHA-family digests; bcrypt, scrypt, Argon2, PBKDF2, and salted or parameterized schemes are not implemented.
- File mode depends on the formats and encryption methods enabled in the linked libarchive build.
- PDF mode requires qpdf to be installed and available in PATH.
- Password-protected Office documents are not currently supported.
- Recovery is limited by the configured keyspace and available hardware; finding a password is not guaranteed.

## Design decisions

- Rust stable, edition 2024.
- Standard ownership and borrowing; unsafe code is forbidden.
- Avoid unnecessary dependencies.
- Use `std::thread::scope` for scoped parallelism.
- Handle arithmetic overflow explicitly.
- Do not claim performance improvements without reproducible measurements.
- Use the software only with files and hashes you own or are authorized to assess.
