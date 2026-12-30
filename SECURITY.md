# Security Policy

## Supported Versions

Security fixes are provided for the latest minor release on `main`:

| Version | Supported |
| --- | --- |
| `0.3.x` | Yes |
| `< 0.3.0` | No |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for security vulnerabilities.

Instead, report vulnerabilities privately via GitHub Security Advisories:
- Go to **Security → Advisories → Report a vulnerability** on `Mothanburg/dropmill`.

Please include:
- Affected version and platform (OS, architecture, FFmpeg version)
- Clear reproduction steps or proof-of-concept input
- Expected impact

We aim to acknowledge reports within 72 hours and coordinate a fix before public disclosure.

## Security Model

DropMill is designed for local offline file processing:
- **No network telemetry**: DropMill makes no outbound network requests at runtime.
- **No shell interpolation**: External `ffmpeg` / `ffprobe` processes are invoked directly via `std::process::Command` argument arrays (`-nostdin`, `-xerror`, `-safe 1` on concat manifests).
- **Safe file handling**: Symlinks are skipped during directory traversal, outputs are written to same-directory temporary files and committed with no-clobber semantics, and DropMill never overwrites existing files.
- **Dependency hygiene**: Dependencies are locked via `Cargo.lock` and audited continuously in CI with `cargo-deny`.
