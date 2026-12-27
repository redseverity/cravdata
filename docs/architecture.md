# Architecture

## Execution flow

```text
argv
  -> cli::parse
  -> config::Settings::validate
  -> benchmark | hash | file
                   |       |
             candidate::CandidateSpace
                   |
             executor::execute_batch
                   |
             validator (digest | archive | PDF | Office)
                   |
             checkpoint + progress + report
```

The CLI has exactly two recovery modes: `hash` and `file`. Format-specific implementations are internal validators selected by `file` detection; formats never become separate CLI commands.

## Modules

- `cli`: command routing, option parsing, help, and version action.
- `config`: one validated settings model shared by all modes.
- `engine::candidate`: validates character sets, calculates checked keyspace cardinality, and decodes candidate indices.
- `engine::executor`: bounded, deterministic work partitioning, shared by hash and file validation.
- `engine::checkpoint`: versioned checkpoint serialization, SHA-256 integrity checks, atomic persistence, lock management, and file fingerprints.
- `engine::progress`: progress, elapsed time, and throughput reporting.
- `engine::hash`: direct digest validators.
- `engine::file`: file signature detection and format dispatch.
- `engine::file` validators: libarchive, qpdf, and optional py7zr/msoffcrypto-tool adapters.
- `ui`: help, human-readable summaries, JSON serialization, and safe report formatting.
- `main`: process boundary, dispatch, and exit-code policy.

## Candidate space and executor

For an alphabet of size `b` and candidate lengths `m..=n`, cardinality is `N = sum(b^k, k=m..=n)`. All arithmetic is checked using `u128`. `CandidateSpace` precomputes powers and decodes into a reusable per-worker string buffer. `execute_batch` partitions contiguous index ranges across at most 64 workers and stops cooperatively when a validator reports a match.

Hash and file engines use the same executor and 50,000-candidate batches. The validator is the only mode-specific part of a candidate check. The benchmark retains a separate deterministic checksum workload and does not invoke password validators.

## Validators

- Hash validators compare raw digest bytes and validate digest lengths before starting. Direct MD/SHA digests and parameterized PBKDF2-HMAC-SHA1/SHA256/SHA512 use the same candidate executor; PBKDF2 salt and iteration count are part of the checkpoint fingerprint.
- Archive validation opens each candidate using libarchive and streams entry data through a fixed-size buffer. The exact format/encryption support is determined by the native libarchive build.
- 7z validation uses the optional py7zr adapter; the archive password is passed through stdin and archive contents are tested without extracting to a user-visible directory. PDF validation calls qpdf and sends the candidate through stdin via `--password-file=-`.
- Office validation is optional. The msoffcrypto-tool adapter sends the password through stdin and decrypts into a temporary file so the document is not retained in memory or written to a user-selected output path. qpdf, py7zr, and msoffcrypto-tool child processes have a 120-second timeout; a timeout aborts the batch and leaves the last committed checkpoint intact.

qpdf and Office validators currently start one external process per candidate. This is a known performance limitation; a persistent or in-process backend should be considered only when it can preserve equivalent password-validation semantics and security.

## Checkpoint format and durability

Checkpoint version 2 contains a mode identifier, target/configuration fingerprint, total keyspace, next uncompleted index, and SHA-256 checksum over the serialized payload. Writes use a same-directory temporary file, `fsync`, atomic rename, and parent-directory sync. A sidecar lock prevents concurrent writers. Linux stale locks are recovered by checking the recorded PID. File target fingerprints include content length and SHA-256, so replacing content at the same path invalidates a checkpoint.

The next index advances only after a complete batch. If interrupted during a batch, that batch can be repeated; it is never skipped. Hash and file checkpoints are independent and versioned.

## Error and exit policy

Configuration, candidate-space, checkpoint, I/O, worker, and validator setup errors are reported distinctly. Unsupported formats and unencrypted inputs fail before search begins. Exit code 0 means match or successful benchmark, 1 means an error, and 2 means keyspace exhaustion without a match.

## Security boundaries

- No `unsafe` Rust code is permitted by the crate lint.
- Passwords are not passed in process arguments to qpdf or Python validators.
- Password candidates are not written to checkpoints or JSON report files.
- File content is fingerprinted before search and rechecked before completion.
- Archive data is streamed rather than fully loaded into memory.
- Use only targets owned by the operator or explicitly authorized for assessment.

## Current limitations

- Direct MD5/SHA digests are unsalted; PBKDF2-HMAC-SHA1/SHA256/SHA512 is supported with explicit salt and round parameters.
- Archive encryption support depends on libarchive's compiled-in formats and codecs.
- Office support depends on the optional msoffcrypto-tool package and its supported Office encryption schemes.
- qpdf, 7z, and Office process startup cost limits throughput; each external validation process is bounded by a 120-second timeout.
- Keyspace cardinality is bounded by `u128`; abrupt termination may repeat one active batch.
