# Contributing to DropMill

Thank you for your interest in contributing to DropMill! This guide explains how to set up your environment, follow project standards, and submit pull requests.

## Repository Layout

- `crates/dropmill-i18n`: Unified `rust-i18n` localization files (`locales/en.yml`, `locales/zh-CN.yml`) and key/placeholder parity tests.
- `crates/dropmill-core`: Input discovery, natural sorting, resource concurrency gates, cancellation, and atomic no-clobber commits.
- `crates/dropmill-media`: EXIF-aware image decoding, `ffprobe` parsing, FFmpeg execution, and hardware/software encoder probing.
- `crates/dropmill-tools`: Static tool registry, parameter validation, `EffectiveDisplay`, `PlanSummary`, and tool recipes.
- `crates/dropmill-cli`: Clap CLI frontend with `--dry-run` and `--json` support.
- `crates/dropmill-gui`: GPUI desktop application, interactive behavioral tests, and Linux headless screenshot regression tests.

## Development Setup

1. Install stable Rust (`rust-toolchain.toml` pins `stable` with `rustfmt` and `clippy`).
2. Install `ffmpeg` and `ffprobe` on your `PATH` to run video tests.
3. On Linux, install the desktop and Vulkan/Mesa dependencies listed in `.github/workflows/ci.yml`.

## Coding & Quality Standards

Before opening a pull request, verify all checks locally:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings
cargo test --workspace --features test-support --locked
```

For media and GUI screenshot regression tests on Linux:

```sh
DROPMILL_MEDIA_TESTS=1 DROPMILL_SCREENSHOTS="$PWD/target/screenshots" \
  cargo test --workspace --features test-support --locked
```

### Key Rules

- **Localization**: Never hardcode user-facing copy or error messages in Rust source files. Add keys to both `crates/dropmill-i18n/locales/en.yml` and `crates/dropmill-i18n/locales/zh-CN.yml` and verify `cargo test -p dropmill-i18n`.
- **Workspace Lints**: All crates inherit `[workspace.lints]` from the root `Cargo.toml` (`dbg!`, `todo!`, `unimplemented!`, and `redundant_clone` are denied; `unsafe_code` requires justification and a `// SAFETY:` comment).
- **Dependencies**: Any new crate must pass `cargo deny check` against `deny.toml` (GPL-3.0-or-later compatible licenses, no known advisories).
- **UI Changes**: Add or update interactive GPUI tests in `crates/dropmill-gui/src/tests/` and inspect rendered screenshots across Light/Dark, EN/ZH, and Wide/Narrow viewports.
- **Adding a Tool**: Follow [docs/tools.md](docs/tools.md).

## Pull Request Process

1. Fork the repository and create a feature or fix branch from `main`.
2. Keep commits focused and use clear commit messages (Conventional Commits recommended, e.g. `feat:`, `fix:`, `docs:`, `refactor:`).
3. Update `CHANGELOG.md` under `## [Unreleased]` for user-visible changes.
4. Ensure all CI checks (`checks`, `audit`, and `native` matrix builds) pass.
