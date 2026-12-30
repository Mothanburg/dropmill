# Build & Release Guide

DropMill uses two GitHub Actions workflows:

- **[CI](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml)**: Runs on pull requests and pushes to `main`. Executes formatting, strict Clippy, i18n parity, `cargo-deny` audit, and three-platform test matrices (with FFmpeg media tests and offscreen GUI screenshots on Linux), plus release builds and slim portable archive smoke verification on `main` pushes and manual dispatches.
- **[Release](https://github.com/Mothanburg/dropmill/actions/workflows/release.yml)**: Runs on `v*` tags. Builds verified portable archives across all three platforms, generates `SHA256SUMS`, extracts the matching release notes from `CHANGELOG.md`, and creates a **draft GitHub Release** for maintainer review.

| Platform Artifact | Rust Target | Archive Contents |
|---|---|---|
| `DropMill-<ver>-x86_64-pc-windows-msvc.zip` | `x86_64-pc-windows-msvc` | `dropmill-gui.exe`, `dropmill.exe`, `LICENSE`, `README*.md`, `THIRD-PARTY-NOTICES.txt` |
| `DropMill-<ver>-x86_64-unknown-linux-gnu.tar.gz` | `x86_64-unknown-linux-gnu` | `dropmill-gui`, `dropmill`, `LICENSE`, `README*.md`, `THIRD-PARTY-NOTICES.txt` |
| `DropMill-<ver>-aarch64-apple-darwin.zip` | `aarch64-apple-darwin` | `DropMill.app`, `dropmill`, `LICENSE`, `README*.md`, `THIRD-PARTY-NOTICES.txt` |

## Cutting a Release

1. Update `workspace.package.version` in the root `Cargo.toml`, refresh `Cargo.lock`, and move items from `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD` in `CHANGELOG.md` (with updated comparison links).
2. Merge to `main` and confirm all jobs in `ci.yml` pass.
3. Create and push the matching tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.
4. Wait for `release.yml` to assemble all three platform archives and create the draft release under [Releases](https://github.com/Mothanburg/dropmill/releases).
5. Review the release notes, checksums, and `THIRD-PARTY-NOTICES.txt`, then publish the draft.

## Verifying Downloads

Place the downloaded archive and `SHA256SUMS` in the same folder:

```powershell
# Windows
Get-FileHash .\DropMill-*-windows-msvc.zip -Algorithm SHA256
```

```sh
# Linux
sha256sum -c SHA256SUMS --ignore-missing

# macOS
shasum -a 256 DropMill-*-apple-darwin.zip
```
