# DropMill

English | [简体中文](README_zh.md)

[![CI](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-087f72.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/rust-2024%20%28MSRV%201.88%29-orange.svg)](rust-toolchain.toml)

An extensible, local, cross-platform desktop & CLI workbench for **Map / Reduce** batch file tools, built with **Rust** and **GPUI**. Drop files or folders into a rich multi-tab workspace to process individual files in parallel (**Map**, 1→1) or combine ordered lists into a single output (**Reduce**, N→1)—with identical defaults, live parameter inference, atomic safe outputs, and execution logic shared between the GUI and CLI. DropMill currently ships with built-in PDF and FFmpeg media tools, and any new file tool fitting Map or Reduce semantics can plug into the same shell.

![DropMill Workspace](assets/screenshot-workspace.png)

## Features

- **Extensible Map & Reduce Architecture**: Every tool is modeled as **Map** (one output per input, parallelized with individual retry) or **Reduce** (an ordered input list combined into a single output). The core runner, UI workspace, and CLI are tool-agnostic—new tools register into `dropmill-tools` without modifying the shell.
- **Rich Multi-Tab Workspace**: Run multiple tasks concurrently in tabs, reorder items by drag-and-drop or keyboard, filter by status, double-click images to preview, and inspect full planned output specs before running.
- **Smart Live Parameters**: Output paths and derived settings automatically infer sensible defaults from your inputs directly inside the controls—manual edits stay locked across input updates, and quality presets bidirectionally sync with advanced sliders (`CRF`, `Quantizer`, `JPEG quality`, `WebP quality`).
- **Safe Atomic Outputs**: Writes to same-directory temporary files, verifies output integrity, auto-numbers conflicting filenames (`book (2).pdf`), never overwrites existing files, and cleans up incomplete files on cancel.
- **Native Performance & Zero Telemetry**: Standalone native binaries with no Python runtime, no Electron, and no network access.
- **Bilingual UI & CLI**: Unified `rust-i18n` localization for English and Simplified Chinese with instant runtime switching.

## Built-in Tools

DropMill ships with four built-in document and media tools today. Any additional file-processing task that fits **Map** (1→1) or **Reduce** (N→1) can be added via the same tool registry—see [Adding a New Tool](docs/tools.md).

| Tool | CLI Subcommand | Model | Behavior & Defaults |
|---|---|---|---|
| **Images to PDF** | `image-to-pdf` | Reduce | JPEG/PNG/BMP/TIFF/WebP → multi-page PDF. Applies EXIF orientation, composites transparency onto white, infers portrait/landscape median page width (capped at 1440 / 2160 px), JPEG quality `60 / 75 / 88`. |
| **Compress Videos** | `video-compress` | Map | Batch resize & re-encode. Defaults to H.265, MP4, AAC, shortest edge capped at `720 px` (no upscaling). Hardware encoder auto-detection with automatic software fallback. |
| **Join Videos** | `video-concat` | Reduce | Normalizes resolution, aspect ratio (16:9 or 9:16 chosen by dominant duration), frame rate (capped at 60 fps), and audio (pads silence for silent clips) before lossless stream concatenation. Defaults to H.264, MP4, AAC. |
| **Video to WebP** | `video-to-webp` | Map | Animated WebP conversion. Defaults to longest edge `1000 px`, `15 fps`, infinite loop (`0`), no audio, WebP quality `45 / 60 / 80`. |

## Download & Quick Start

Download prebuilt portable archives from [Releases](https://github.com/Mothanburg/dropmill/releases) (or latest CI artifacts in [Actions](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml)).

| Platform | Archive | Desktop App | CLI |
|---|---|---|---|
| Windows x64 | `DropMill-<ver>-x86_64-pc-windows-msvc.zip` | `dropmill-gui.exe` | `dropmill.exe` |
| Linux x64 | `DropMill-<ver>-x86_64-unknown-linux-gnu.tar.gz` | `./dropmill-gui` | `./dropmill` |
| macOS Apple Silicon | `DropMill-<ver>-aarch64-apple-darwin.zip` | `DropMill.app` | `./dropmill` |

**FFmpeg Requirement**: `image-to-pdf` works out of the box with no external dependencies. Video tools require `ffmpeg` and `ffprobe` on your `PATH` (or configured in **Settings → FFmpeg directory**). Animated WebP requires FFmpeg built with `libwebp_anim` or `libwebp`.

### Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T` / `Ctrl+W` | New / close task tab |
| `Ctrl+Tab` | Switch task tab |
| `Ctrl+A` / `Delete` | Select all visible / remove selected items |
| `↑` / `↓`, `Shift+↑` / `↓` | Move / extend selection |
| `Alt+↑` / `↓` | Reorder selected file |
| `F5` | Run current task |
| `Escape` | Close settings, drawer, preview, or dialog |

## CLI Usage

The CLI shares the exact same tool registry, parameter validation, and planning engine as the GUI.

```sh
dropmill image-to-pdf ./scans -o book.pdf
dropmill video-concat clip1.mp4 clip2.mkv -o merged.mkv --codec h265
dropmill video-compress ./videos --size 720 --quality balanced
dropmill video-compress ./videos -o ./output --format mkv --codec h264 --crf 22
dropmill video-compress ./videos --format avi --codec mpeg4 --qscale 5
dropmill video-concat a.mov b.ts -o merged.ts --no-audio
dropmill video-to-webp demo.mp4 --max-side 800 --fps 15
dropmill image-to-pdf --files-from pages.txt --dry-run --json
```

### Supported Video Containers & Codecs

| Container (`--format`) | Video Codecs (`--codec`) | Audio (`--audio`) |
|---|---|---|
| `mp4`, `mkv`, `mov`, `ts` | `h264`, `h265` | `aac`, `none` |
| `avi` | `mpeg4` | `mp3`, `none` |

Run `dropmill <subcommand> --help` for full option details. Exit codes: `0` success, `1` execution/partial failure, `2` invalid arguments, `130` interrupted.

## Architecture

```text
crates/
├── dropmill-i18n   # Unified rust-i18n locale bundles (en.yml, zh-CN.yml) & parity tests
├── dropmill-core   # Inputs, natural sorting, resource gates, cancellation, atomic commits
├── dropmill-media  # Optional media helpers: EXIF image decoding, ffprobe, FFmpeg runner & encoder probing
├── dropmill-tools  # Extensible Map/Reduce tool registry, parameter model, EffectiveDisplay, PlanSummary & recipes
├── dropmill-cli    # Clap CLI frontend with JSON output & signal handling
└── dropmill-gui    # Modular GPUI desktop application, interactive & offscreen screenshot tests
```

## Building from Source

Requires Rust 2024 (MSRV `1.88`) and Cargo. See [.github/workflows/ci.yml](.github/workflows/ci.yml) for Linux system libraries and Windows SDK `fxc.exe` setup.

```sh
# Build CLI only (no GUI system libraries required)
cargo build --release --locked -p dropmill-cli

# Build full workspace
cargo build --workspace --release --locked

# Run formatting, strict clippy, and full test suite (including FFmpeg & GUI tests)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings
DROPMILL_MEDIA_TESTS=1 DROPMILL_SCREENSHOTS="$PWD/target/screenshots" \
  cargo test --workspace --features test-support --locked

# Build a verified portable archive under dist/
python3 packaging/package.py
```

## Documentation & Community

- [Changelog](CHANGELOG.md)
- [Contributing Guide](CONTRIBUTING.md)
- [Development & Testing](docs/development.md)
- [Adding a New Tool](docs/tools.md)
- [Release Process](docs/release.md)
- [Security Policy](SECURITY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)

## License

DropMill is licensed under the [GNU General Public License v3.0 or later](LICENSE). FFmpeg is not bundled and must be installed separately by the user.
