# cravdata

A Rust command-line tool for deterministic CPU keyspace benchmarking and offline password verification against supported hashes and protected files in authorized environments.

## Command model

Cravdata has three top-level modes:

- `cravdata` runs the deterministic keyspace benchmark.
- `cravdata hash` verifies candidate strings against a supported direct digest.
- `cravdata file` detects a protected file format and dispatches to its internal validator. File formats do not get separate CLI subcommands.

## Current capabilities

- Parallel candidate generation and execution shared by hash and file validators.
- Direct MD5, SHA-1, SHA-224, SHA-256, SHA-384, and SHA-512 digest verification.
- Salted PBKDF2-HMAC-SHA1, PBKDF2-HMAC-SHA256, and PBKDF2-HMAC-SHA512 verification with explicit salt and iteration parameters.
- Encrypted ZIP and other supported archive verification through libarchive, subject to the native library's enabled formats and encryption methods. ZIP ZipCrypto and ZIP AES-256 are fixture-tested. Recognized archives that the installed backend cannot inspect are rejected instead of being reported as a completed no-match search.
- Encrypted 7z verification through the native Rust AES-256 backend, including encrypted headers.
- Encrypted PDF verification through qpdf.
- Encrypted Microsoft Office document verification through the optional `msoffcrypto-tool` Python package. The backend supports the Office encryption variants implemented by that package; it is not a guarantee for every historical or proprietary document type.
- Configurable character sets, candidate lengths, worker counts, progress reporting, and checkpoint/resume.
- Versioned SHA-256-checksummed checkpoints, file-content fingerprints, atomic replacement, and an exclusive checkpoint lock.
- Human-readable and JSON output. JSON report files deliberately omit recovered passwords.

Formats without a validator are rejected with an explicit unsupported-format message. Unencrypted files are rejected rather than reported as an unsuccessful password search.

## Requirements

- Rust stable (the minimum supported Rust version is 1.85), with `rustfmt` and `clippy` components. With rustup, install them using `rustup component add rustfmt clippy`.
- Native libarchive development files for `libarchive2`, including ACL, BLAKE2, and compression development libraries.
- `qpdf` for PDF inputs.
- Python 3 and `msoffcrypto-tool` for encrypted Office inputs; `unrar` for RAR inputs.

On Kali/Debian, install the core build and PDF dependencies:

```bash
sudo apt update
sudo apt install build-essential cmake clang libclang-dev libarchive-dev libacl1-dev libb2-dev libzstd-dev liblz4-dev libxml2-dev libssl-dev zlib1g-dev libbz2-dev liblzma-dev qpdf ghostscript p7zip-full unrar
```

Optional Python validators can be installed together in a virtual environment:

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements-optional.txt
```

Keep that environment active when running cravdata so `python3` resolves to the environment containing the Office validator. 7z uses the native Rust backend; `msoffcrypto-tool` handles supported encrypted Office formats.

## Build and quality checks

```bash
cargo build --locked --release
cargo test --locked --all-targets
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
```

GitHub Actions runs formatting, tests, release build, and Clippy on pushes and pull requests.

## Examples

Hash search:

```bash
cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 8 --threads 4 HASH_HEXADECIMAL
```

PBKDF2-SHA256:

```bash
cravdata hash --algorithm pbkdf2-sha256 --salt 73616c74 --rounds 600000 --charset abc123 --min 1 --max 8 HASH_HEXADECIMAL
```

Protected file search (one command for ZIP, 7z, PDF, supported Office documents, and archive formats enabled by the installed libarchive build):

```bash
cravdata file --charset abc123 --min 1 --max 8 --threads 4 ./protected-file
```

Resume a long-running search:

```bash
cravdata file --charset abc123 --min 1 --max 8 --threads 4 --checkpoint file.state ./protected-file
```

Machine-readable output and safe report files:

```bash
cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 8 --json HASH_HEXADECIMAL
cravdata file --charset abc123 --min 1 --max 8 --report-json report.json ./protected-file
```

`--json` writes a result object to standard output and includes the recovered password when a match is found. `--report-json` writes a summary file without the recovered password. Treat terminal output as sensitive.

## CLI behavior

- `--quiet` suppresses progress and detailed summaries; the final match/no-match result is still printed.
- `--verbose` prints the effective non-secret configuration.
- `--version` prints the package version.
- Exit code `0` means a match or successful benchmark; `1` means an error; `2` means the configured search space was exhausted without a match.
- Hash and file searches exhaust the configured keyspace unless a match is found.
- Candidate lengths are limited to 1–10,000; worker counts are limited to 1–64, character sets to 4,096 symbols; keyspace arithmetic is checked against `u128`.

## Checkpoint guarantees and limitations

Checkpoints use a versioned format with a SHA-256 integrity checksum. Writes use a temporary file, `fsync`, and atomic rename. A kernel-managed advisory lock prevents two cravdata processes from concurrently updating the same checkpoint and is released automatically when the owning process exits; no stale-PID cleanup or /proc probing is required. File checkpoints bind to a SHA-256 fingerprint of the file contents, not merely its path. Charset, length range, target, and algorithm must match on resume. The last active batch can be repeated after abrupt termination; no candidates are skipped.

Progress is committed in batches of 50,000 candidates. A crash can therefore repeat up to one batch. The checkpoint is removed after a match or complete keyspace exhaustion.

## Performance notes

Candidate decoding reuses per-worker buffers, and all validators share the same bounded parallel executor. Archive data is streamed through a fixed-size buffer. PDF, 7z, and libarchive validation run in persistent isolated native workers with util-linux prlimit address-space ceilings and hard parent-side timeouts; workers are reused across candidates. The optional Office backend now reuses one persistent Python worker per executor thread and batch, reducing interpreter startup overhead; RAR still uses one unrar process per candidate. The tool reports measured candidate throughput instead of claiming a fixed performance level.

## Security and scope

PDF passwords are sent over a private binary pipe to the isolated qpdf worker. Office and RAR passwords are sent through standard input, never process command-line arguments. Candidate passwords are not written to checkpoints or JSON report files. The recovered password is printed only as the explicit final result (or included in `--json` output). Use this software only with hashes and files you own or are explicitly authorized to assess.

## Limitations

- Hash mode supports direct MD5 and SHA-family digests, PBKDF2-HMAC-SHA1/SHA256/SHA512, bcrypt, scrypt, and Argon2 encoded hashes. Cost parameters for encoded password hashes are bounded to prevent untrusted inputs from requesting excessive resources.
- File format support depends on the validator and native libraries installed. ZIP support depends on libarchive capabilities; RAR requires the `unrar` backend; 7z uses the native Rust AES-256 backend.
- Isolated file-validator workers require util-linux `prlimit` on Linux so their address-space ceilings can be enforced by the operating system.
- The Office backend is optional and depends on `msoffcrypto-tool` and its supported encryption schemes.
- File resource ceilings are configurable with `--max-file-size-mib`, `--max-archive-entries`, `--max-entry-size-mib`, `--max-expanded-size-mib`, and `--validator-timeout-secs`. The input-size limit defaults to 2 GiB; set `--max-file-size-mib 0` to disable only the input-size ceiling. Archive expansion, entry count, memory, and timeout limits remain enforced. `--memory-budget-mib` controls memory-hard hash concurrency and file-validator concurrency; file mode uses a conservative 128 MiB per-worker estimate, and native, Office, and RAR worker processes receive OS-enforced address-space limits.
- The RAR validator uses one external process per candidate. Office validation reuses a persistent worker per executor thread and batch. External RAR and Office operations default to a 120-second per-candidate timeout, configurable with `--validator-timeout-secs`. PDF, 7z, and libarchive validators run in persistent isolated native workers with OS-enforced address-space limits and hard parent-side timeouts. Archive workers enforce entry and expansion ceilings while streaming data. SIGINT stops candidate execution and retains the last committed checkpoint; the active batch is safely repeated on resume.
- Archive formats and encryption methods are only supported when enabled by the linked libarchive build; a recognized but unreadable archive is rejected explicitly.
- Keyspace cardinality is limited to `u128`.
