# Architecture

## Execution flow

```text
argv
  -> cli::parse
  -> Settings::validate
  -> selected engine (benchmark, hash search, or archive verification)
  -> UI report
```

The CLI parses arguments and constructs validated settings. Each engine receives a dedicated configuration and returns a structured report.

## Modules

- `cli`: argument parsing, subcommands, and option handling.
- `config`: application settings and validation.
- `engine`: keyspace calculations, deterministic benchmark, hash candidate search, archive and PDF password verification, and checkpoint handling.
- `ui`: help text, effective configuration, and benchmark reporting.
- `main`: process boundary, engine dispatch, and exit codes.

## Keyspace model

For an alphabet containing `b` symbols and candidate lengths from `m` through `n`, the keyspace cardinality is:

`N = b^m + b^(m+1) + ... + b^n`

Cardinality calculations use checked `u128` arithmetic. Values that exceed `u128` are rejected. Work is divided into contiguous ranges across worker threads.

## Benchmark engine

The benchmark processes at most `--iterations` indices. Each worker calculates a checksum for its assigned range; XOR combination keeps the result deterministic across worker counts. The benchmark does not generate candidate strings or perform cryptographic verification.

## Hash engine

Hash mode generates candidates from the configured character set and compares direct digests using the selected algorithm: MD5, SHA-1, SHA-224, SHA-256, SHA-384, or SHA-512. It searches the full configured keyspace unless a match is found. Salted and parameterized password-hashing schemes are outside the current implementation.

## Archive engine

File mode uses the native libarchive integration to open an archive with each candidate passphrase and read encrypted entry data. A candidate is accepted only when encrypted content is successfully read. Supported formats and encryption methods depend on the linked libarchive build. ZIP ZipCrypto and AES-256 have been tested.

PDF mode invokes `qpdf --show-encryption` for each candidate and supplies the password through standard input using qpdf password-file support, avoiding password exposure in process arguments. A candidate is accepted only when qpdf does not report an incorrect password and confirms the document is encrypted.

## Checkpointing

Hash and file searches can persist progress using `--checkpoint`. Checkpoints are written atomically after completed batches of 50,000 candidates. Resume validation checks the target, character set, and minimum/maximum lengths. Worker count may change. An abrupt interruption can cause part of the active batch to be repeated.

## Reliability and security

- `unsafe_code = "forbid"`.
- Checked arithmetic is used for keyspace and progress counters.
- Invalid ranges, duplicate character-set symbols, checkpoint mismatches, and I/O failures return explicit errors.
- Worker counts are bounded by configuration.
- No performance claim should be made without a reproducible benchmark.
- Use only files and hashes you own or are authorized to assess.

## Current limitations

- Keyspace cardinality is limited to `u128`.
- Hash mode supports direct unsalted MD5 and SHA-family digests only.
- File mode depends on libarchive's compiled-in format and encryption support.
- PDF mode requires the `qpdf` executable in `PATH`.
- Password-protected Office documents are not implemented.
