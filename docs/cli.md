# CLI and configuration

## Default mode: keyspace benchmark

The default mode runs a deterministic CPU benchmark. It requires `--charset` and accepts the following options:

| Option | Rule |
|---|---|
| `-m, --min` | Integer from 1 to 10,000 |
| `-x, --max` | Integer from 1 to 10,000 |
| `-t, --threads` | Integer from 1 to 256 |
| `-c, --charset` | Non-empty string with no duplicate Unicode symbols |
| `-n, --iterations` | Positive integer; defaults to 1,000,000 |
| `-v, --verbose` | Print the effective configuration |
| `-h, --help` | Display help |

Example:

```bash
cravdata --charset abc123 --min 1 --max 5 --threads 4 --iterations 250000 --verbose
```

## PDF mode

PDF mode searches encrypted PDF documents using `qpdf` as the password verifier. The `qpdf` executable must be installed and available in `PATH`.

```bash
cravdata pdf --charset abc123 --min 1 --max 6 --threads 4 [--checkpoint pdf.state] <pdf_path>
```

Both user and owner passwords accepted by qpdf may validate. PDF mode uses the same charset, length, thread, and checkpoint options as file mode.

## Hash mode

Hash mode performs an offline search across the complete configured keyspace. It requires a hexadecimal target digest and `--charset`.

```bash
cravdata hash --algorithm sha256 --charset abc123 --min 1 --max 8 --threads 4 --checkpoint hash.state TARGET_DIGEST
```

Supported algorithms: `md5`, `sha1`, `sha224`, `sha256`, `sha384`, and `sha512`. `--iterations` is available only in benchmark mode. Checkpoints are saved after completed batches and allow a search to resume.

## File mode

File mode searches for a password that verifies an encrypted archive supported by the linked libarchive build.

```bash
cravdata file --charset abc123 --min 1 --max 8 --threads 4 --checkpoint archive.state ./archive.zip
```

The archive path is positional. ZIP ZipCrypto and AES-256 have been tested. Support for other formats and encryption methods depends on the native libarchive build.

## Shared behavior

- `--min` and `--max` accept values from 1 to 10,000; the minimum cannot exceed the maximum.
- `--threads` accepts values from 1 to 256.
- Character sets must be non-empty and cannot contain duplicate Unicode symbols.
- Hash, file, and PDF modes search the entire configured keyspace by default.
- `--checkpoint` is available only in hash, file, and PDF modes. The checkpoint configuration must match the target, character set, and length range when resuming.
- Long-option abbreviations are rejected. The `--option=value` syntax is supported.
- Use only targets you own or are explicitly authorized to assess.
