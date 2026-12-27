# cravdata

A Rust command-line tool for CPU keyspace benchmarking and offline recovery of hashes, encrypted archive passwords, and protected PDF passwords in authorized environments.

## Features

- Parallel, deterministic keyspace benchmarking.
- Offline candidate search for unsalted MD5, SHA-1, SHA-224, SHA-256, SHA-384, and SHA-512 digests.
- Encrypted archive password verification through `libarchive` (including tested ZIP ZipCrypto and AES-256 support).
- Password verification for encrypted PDFs through `qpdf`.
- Configurable character sets, minimum/maximum candidate lengths, and worker threads.
- Full configured keyspace search by default in `hash` and `file` modes.
- Automatic checkpoints and resume support through `--checkpoint`, saved every 50,000 completed candidates.

## System dependencies

`libarchive2` builds against the native libarchive library. On Kali/Debian, install the build dependencies with:

```bash
sudo apt update
sudo apt install build-essential cmake clang libclang-dev libzstd-dev libacl1-dev liblz4-dev libxml2-dev libssl-dev zlib1g-dev libbz2-dev liblzma-dev
```

## Build and test

```bash
cargo build --release
cargo test
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
```

## Hash recovery

```bash
./target/release/cravdata hash \
  --algorithm sha256 \
  --charset abc123 \
  --min 1 \
  --max 8 \
  --threads 4 \
  --checkpoint hash.state \
  HASH_HEXADECIMAL
```

Supported algorithms: `md5`, `sha1`, `sha224`, `sha256`, `sha384`, and `sha512`.

## Encrypted archive recovery

```bash
./target/release/cravdata file \
  --charset abc123 \
  --min 1 \
  --max 8 \
  --threads 4 \
  --checkpoint archive.state \
  ./archive.zip
```

The archive format is detected by libarchive. ZIP ZipCrypto and AES-256 have been tested. Other archive formats and encryption methods depend on the features enabled in the installed libarchive build. This mode targets encrypted archives. Use `pdf` mode for password-protected PDF documents; Office documents are not currently supported.

## Checkpoints

Checkpoints are written atomically after each 50,000-candidate batch. To resume after an interruption, rerun the same command with the same checkpoint path. The target, character set, and length range must match the checkpoint; the worker count may change. A process interrupted during a batch may repeat part of that batch. The checkpoint is removed after a match or after the configured keyspace is exhausted.

## Limitations

- Keyspace cardinality is calculated with `u128`; larger keyspaces are rejected.
- Recovery time depends on the keyspace, archive format, encryption method, and hardware. A match is not guaranteed.
- File mode verifies encrypted archives supported by the linked libarchive build. PDF mode uses `qpdf` to verify encrypted PDF passwords. Office documents are not currently supported.
- Hash mode supports direct, unsalted digests only. bcrypt, scrypt, Argon2, PBKDF2, and salted or parameterized password hashes are not supported.
- Use this software only with files and hashes you own or are explicitly authorized to assess.
