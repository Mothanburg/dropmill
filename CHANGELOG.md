# Changelog

All notable changes to DropMill will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2026-12-30

### Added

- Unified localization crate `dropmill-i18n` backed by `rust-i18n` (`en.yml`, `zh-CN.yml`) with automated key and placeholder parity tests across all workspace crates.
- Single-source-of-truth `EffectiveDisplay` and `PlanSummary` APIs in `dropmill-tools` driving both planning and live inspector previews.
- Bidirectional synchronization between quality presets (`Small` / `Balanced` / `High`) and advanced quality controls (`CRF`, `Quantizer`, `JPEG quality`, `WebP quality`), including a `Custom` indicator when manually overridden.
- Slider direction captions, live numeric preview while dragging, and direct `+/-` stepping from inferred values.
- Full-workspace and home-screen external file drag-and-drop support.
- Open-source governance and engineering standards: English-primary `README.md` + `README_zh.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, GitHub Issue/PR forms, Dependabot, `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`, workspace Rust/Clippy lints, and hardened `ci.yml` + `release.yml` workflows.

### Changed

- Modularized `dropmill-gui` into cohesive `app`, `theme`, `settings`, `state/`, `ui/`, and `tests/` modules.
- Redesigned parameter controls to display blank / default / auto / muted inferred values directly inside inputs and removed the redundant bottom `hints` label box.
- Replaced detached add-file and dropdown buttons with a unified `DropdownButton` split button and upgraded the inspector splitter to `gpui-component`'s native `resize_handle`.
- Synchronized Light and Dark theme tokens (`button_primary*`, `slider_bar`, `ring`, `primary*`) with DropMill's teal accent palette.
- Slimmed portable release archives in `packaging/package.py` by consolidating runtime dependency notices into a single deduplicated `THIRD-PARTY-NOTICES.txt` (reducing archive file count from ~1,049 to ~6) and enabling thin LTO in `[profile.release]`.
- Made `settings.json` language and appearance fields human-readable while remaining backward compatible with legacy numeric values.

### Fixed

- Fixed quality sliders snapping back and failing to drag or commit because `SliderState` was previously recreated mid-drag on re-render.
- Fixed the "Advanced settings" disclosure button being centered instead of left-aligned.
- Fixed duplicate inspector expand/collapse buttons by hiding the toolbar expand button whenever the inspector is open.
- Fixed `-` decrement buttons on `NumberInput` fields being disabled in automatic state and clearing a field producing a validation error instead of reverting to default/auto.
- Fixed inaccurate tooltips on toolbar buttons, compact icon buttons, mode dropdowns, and failed table rows (no longer displaying `0×0` on probe errors).
- Fixed long filename truncation gaps before file extensions and status column text clipping.
- Fixed hardcoded Chinese error messages in core, media, and tool crates leaking into English locales.

## [0.2.0] - 2026-12-30

### Added

- Unified tool registry shared by CLI and GUI (`image-to-pdf`, `video-compress`, `video-concat`, `video-to-webp`).
- Expanded container/codec matrix (`mp4`, `mkv`, `mov`, `ts`, `avi`; `h264`, `h265`, `mpeg4`; `aac`, `mp3`, `none`) and advanced encoding controls.
- Headless Linux GPUI offscreen screenshot test suite and interactive UI tests.

### Changed

- Redesigned desktop layout with multi-tab task bar, virtualized file table, filter/sort toolbar, and collapsible output inspector.

## [0.1.0] - 2026-12-30

### Added

- Initial desktop GUI and CLI implementation for images to PDF, video compression, video concatenation, and animated WebP conversion.
- Cross-platform GitHub Actions build, test, and portable packaging pipeline for Windows, Linux, and macOS.

[Unreleased]: https://github.com/Mothanburg/dropmill/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/Mothanburg/dropmill/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Mothanburg/dropmill/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Mothanburg/dropmill/releases/tag/v0.1.0
