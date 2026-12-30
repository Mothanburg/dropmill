# Development & Verification Guide

## Workspace Architecture

- `dropmill-i18n`: Unified `rust-i18n` localization bundles (`locales/en.yml`, `locales/zh-CN.yml`), `Language` preference parsing (with legacy numeric compatibility), cross-crate `t!` / `tr` helpers, and automated key + placeholder parity tests.
- `dropmill-core`: Input discovery, natural sorting, resource gates (`PROBES`, `IMAGES`, `VIDEO`, `HARDWARE`), cancellation, and atomic no-clobber output reservation & commit. Independent of media or UI crates.
- `dropmill-media`: EXIF-aware image decoding, `ffprobe` parsing, FFmpeg process execution with cancellation/progress streaming, and hardware/software encoder trial discovery.
- `dropmill-tools`: Static tool registry, strong parameter validation, single-source-of-truth `EffectiveDisplay` / `PlanSummary` / `effective_quality_preset` APIs, and Map/Reduce execution recipes.
- `dropmill-cli`: Clap CLI frontend converting arguments into the exact same `Settings` and `ExecutionPlan` used by the desktop app, without initializing GPUI.
- `dropmill-gui`: Modular GPUI desktop application (`app`, `theme`, `settings`, `state/`, `ui/`, `tests/`) with interactive behavioral tests and Linux headless offscreen screenshot regression tests.

## Local Quality Gate

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings
DROPMILL_MEDIA_TESTS=1 DROPMILL_SCREENSHOTS="$PWD/target/screenshots" \
  cargo test --workspace --features test-support --locked
```

If `cargo-deny` is installed locally, run `cargo deny check` to verify advisories, SPDX license compliance, and dependency bans against `deny.toml`.

### Media & Headless GUI Tests

- **Media tests** require `ffmpeg` and `ffprobe` on `PATH` with `libx264`, `libx265`, `libwebp_anim`/`libwebp`, `aac`, `libmp3lame`, `mpeg4`, `flac`, and `lavfi`. Tests synthesize tiny local fixtures—no external downloads.
- **Linux offscreen GUI tests** use `gpui_kit::HeadlessAppContext`, WGPU (Vulkan or Mesa `llvmpipe`), and system fonts (`DejaVu Sans` / `Noto CJK`). Interactive tests cover keyboard navigation, continuous slider dragging, bidirectional quality preset sync, the 4-state parameter lifecycle, left-aligned disclosure layout, inspector toggle visibility, splitter resizing, tooltip safety, live EN↔ZH switching, and 10,000-item batch handling.

## Packaging

`python3 packaging/package.py` produces a slim portable archive under `dist/` containing only the release binaries (`dropmill`, `dropmill-gui` / `DropMill.app`), `LICENSE`, `README.md`, `README_zh.md`, and a single deduplicated `THIRD-PARTY-NOTICES.txt` generated from the runtime dependency graph.
