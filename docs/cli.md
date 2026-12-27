# CLI reference

## Modes

| Invocation | Purpose |
|---|---|
| `cravdata [options]` | Deterministic CPU keyspace benchmark |
| `cravdata hash [options] TARGET_DIGEST` | Offline search against a direct digest |
| `cravdata file [options] TARGET_FILE` | Password verification for supported protected file formats |

PDF, ZIP, 7z, RAR, and Office inputs all use `file`. There are no format-specific CLI subcommands. A recognized ZIP/archive format that the linked libarchive backend cannot inspect is rejected as an error; it is never reported as an exhausted password search.

## Shared options

| Option | Description |
|---|---|
| `-m, --min <length>` | Minimum candidate length (1–10,000) |
| `-x, --max <length>` | Maximum candidate length (1–10,000) |
| `-t, --threads <count>` | Worker count (1–64) |
| `--memory-budget-mib <MiB>` | Aggregate memory budget for memory-hard hash workers and file-validator concurrency (128–65,536; default 256) |
| `-c, --charset <symbols>` | Required unique Unicode symbols |
| `-q, --quiet` | Suppress progress and detailed summaries |
| `-v, --verbose` | Print effective non-secret configuration |
| `--json` | Print machine-readable JSON to stdout |
| `--report-json <path>` | Atomically write a JSON summary without recovered password |
| `-V, --version` | Print version |
| `-h, --help` | Print help |

The charset cannot contain NUL, carriage return, or newline characters. This keeps line-oriented password input to external validators unambiguous.

## Hash mode

```bash
cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 8 --threads 4 TARGET_DIGEST
```

Supported direct algorithms: `md5`, `sha1`, `sha224`, `sha256`, `sha384`, and `sha512`. Digest length and hexadecimal encoding are validated before the search begins. PBKDF2-HMAC-SHA1, PBKDF2-HMAC-SHA256, and PBKDF2-HMAC-SHA512 are also supported with explicit parameters:

```bash
cravdata hash --algorithm pbkdf2-sha256 --salt 73616c74 --rounds 600000 --charset abc123 --min 1 --max 8 TARGET_DERIVED_KEY
```

`--salt` is a non-empty hexadecimal byte string and `--rounds` must be between 1 and 10,000,000. These options are required for PBKDF2 and rejected for direct digest algorithms. bcrypt, scrypt, and Argon2 are supported using their encoded hash strings as the positional target. Use `--algorithm bcrypt`, `--algorithm scrypt`, or `--algorithm argon2`; scrypt and Argon2 accept PHC strings. For safety, encoded cost parameters are bounded (bcrypt cost 4–16; scrypt ln 1–16, r 1–8, p 1–4; Argon2 memory 8–65536 KiB, iterations 1–10, lanes 1–8; aggregate scrypt/Argon2 memory across workers is capped by --memory-budget-mib (default 256 MiB)).

## File mode

```bash
cravdata file --charset abc123 --min 1 --max 8 --threads 4 TARGET_FILE
```

Format dispatch is automatic:

- PDF: native qpdf C++ library through vendored Rust bindings, isolated in a persistent child worker per executor thread. The worker has an OS-enforced address-space limit and a hard parent-side timeout; it is reused rather than spawning one process per candidate.
- ZIP and supported archive formats: libarchive. ZIP ZipCrypto and AES-256 are tested; other formats and encryption methods depend on the linked libarchive build.
- 7z: native Rust AES-256 backend, including encrypted headers. No Python validator is required.
- RAR: the optional `unrar` command-line backend validates RAR archives, including encrypted headers when supported by the installed unrar build. The password is supplied through stdin, not process arguments. RAR fixtures cover encrypted file data and encrypted headers. The CI job installs unrar and requires both fixtures to run with RAR5 support; missing backends or capabilities fail the job rather than silently skipping coverage.
- Encrypted Office compound documents: optional `msoffcrypto-tool` Python backend. Requires the package in the Python 3 environment used by cravdata.

Unknown formats and missing optional backends produce explicit errors instead of a full keyspace search that could never succeed. A supported file must be encrypted; plain files are rejected.

## Checkpoints

```bash
cravdata file --charset abc123 --min 1 --max 8 --threads 4 --checkpoint file.state TARGET_FILE
```

The same command resumes from the last completed batch. Checkpoints include a version, SHA-256 checksum, target fingerprint, charset, length range, algorithm (hash mode), total keyspace, and next candidate index. A lock prevents simultaneous writers. The file fingerprint detects content changes even when the path remains unchanged. Worker count can change when resuming.

Checkpoint writes occur after completed batches of 50,000 candidates. An abrupt interruption can repeat work from the active batch, but completed candidates are not skipped. Checkpoints are removed after a match or complete exhaustion.

## Output and exit codes

- Human-readable output is the default.
- `--json` emits one JSON object to stdout and includes the recovered password when found.
- `--report-json` writes a JSON summary without the recovered password.
- `--quiet` still prints the final match/no-match line.
- Exit code `0`: match found or benchmark completed.
- Exit code `1`: invalid configuration, unsupported input, I/O failure, or runtime error.
- Exit code `2`: complete keyspace searched without a match.

`--iterations` is available only in benchmark mode. `--checkpoint` is available only in hash and file modes.

## External validator timeout

RAR uses the `unrar` child process per candidate. Office uses persistent per-worker Python processes for each executor batch. PDF validation uses an isolated qpdf worker with a hard parent-side timeout. 7z and libarchive validation use persistent isolated native workers with OS address-space limits and hard parent-side timeouts. RAR, Office, and PDF operations are bounded by the configured per-validator timeout. If a process times out or cannot be monitored, the current search batch is aborted and the last committed checkpoint is retained. SIGINT cooperatively stops the active batch; with a checkpoint, the batch is retried on resume, otherwise a new run starts from the beginning.

## File resource ceilings

File resource ceilings are configurable. The input-size limit defaults to 2 GiB; set `--max-file-size-mib 0` to disable only this limit. This does not disable the independent archive expansion, entry-count, memory, or timeout limits. Other defaults are 100,000 archive entries, 1 GiB per expanded entry, 4 GiB aggregate expansion, and 120 seconds per validator. Use `--max-file-size-mib`, `--max-archive-entries`, `--max-entry-size-mib`, `--max-expanded-size-mib`, and `--validator-timeout-secs` to change file limits. Use `--memory-budget-mib` in file or hash mode to cap aggregate worker memory; file concurrency uses a conservative 128 MiB per-worker estimate and memory-hard hashes calculate their algorithm-specific memory costs. PDF/qpdf runs in a separate process with an OS address-space ceiling and a hard parent timeout. 7z and libarchive run in isolated native workers with OS address-space limits and hard parent-side timeouts.
