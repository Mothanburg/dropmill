# DropMill

[English](README.md) | 简体中文

[![CI](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-087f72.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/rust-2024%20%28MSRV%201.88%29-orange.svg)](rust-toolchain.toml)

可扩展的本地跨平台 **Map / Reduce** 批量文件处理桌面工作台与命令行工具，基于 **Rust** 与 **GPUI** 构建。任何符合 **Map（逐个处理，1→1）** 或 **Reduce（合成处理，N→1）** 语义的文件工具，都可以直接接入同一套多标签拖放工作区、实时参数推算、原子安全写出与命令行执行引擎。当前内置图片转 PDF 与 FFmpeg 音视频处理工具，并持续面向更多 Map / Reduce 类工具扩展。

![DropMill 工作区界面](assets/screenshot-workspace.png)

## 核心特性

- **可扩展的 Map / Reduce 架构**：所有工具统一抽象为 **Map**（逐个处理，并行执行且支持单项重试）或 **Reduce**（按列表顺序合成为单一产物）；核心调度、桌面壳层与 CLI 均与具体工具解耦，新工具只需在 `dropmill-tools` 注册即可复用完整界面与命令行能力。
- **高效多标签工作区**：多任务并发执行，支持文件拖拽排序、快捷键多选、按状态筛选、双击图片预览与悬停查看完整预检信息。
- **直觉化参数联动**：输出路径与推算参数在添加输入后直接以浅色默认值体现在输入框内，人工编辑即锁定且不受输入变动覆盖；质量预设与高级滑块（`CRF`、`量化系数`、`JPEG 质量`、`WebP 质量`）双向实时联动。
- **安全原子写出**：同目录临时文件写入、输出完整性校验、同名自动编号（如 `book (2).pdf`）、绝不强制覆盖已有文件，取消时自动清理未提交临时文件。
- **原生轻量、完全本地**：无需 Python 运行时、无 Electron、零遥测联网。
- **统一国际化**：基于 `rust-i18n` 统一管理中英文文案与错误消息，支持运行时无刷新即时切换。

## 内置工具与默认行为

当前内置以下 4 个文档与媒体处理工具；任何满足 **Map（1→1）** 或 **Reduce（N→1）** 语义的新工具均可按相同方式接入，详见 [新增工具指南](docs/tools.md)。

| 工具 | 命令行子命令 | 模型 | 行为与默认值 |
|---|---|---|---|
| **图片合成 PDF** | `image-to-pdf` | Reduce | 支持 JPEG/PNG/BMP/TIFF/WebP。按 EXIF 方向自动旋转，透明区域合成白底；按横竖图分别计算典型页宽中位数（上限 2160 / 1440 px），JPEG 质量 `60 / 75 / 88`。 |
| **视频压缩** | `video-compress` | Map | 批量调整编码与尺寸。默认 H.265、MP4、AAC，短边上限 `720 px`（不放大）；自动探测硬件编码器并在失败时自动回退软件编码。 |
| **视频合并** | `video-concat` | Reduce | 按时长占优方向自动推荐 16∶9 或 9∶16 画布，短边最高 1080、帧率最高 60，等比缩放补边、无音轨自动补静音后拼接。默认 H.264、MP4、AAC。 |
| **视频转 WebP** | `video-to-webp` | Map | 生成循环播放的 WebP 动图。默认长边上限 `1000 px`、帧率上限 `15 fps`、无限循环（`0`）、无音频，WebP 质量 `45 / 60 / 80`。 |

## 下载与快速开始

从 [Releases](https://github.com/Mothanburg/dropmill/releases) 下载对应平台的便携压缩包（也可在 [Actions](https://github.com/Mothanburg/dropmill/actions/workflows/ci.yml) 最新构建中获取产物）：

| 平台 | 发行包 | 图形界面 | 命令行 |
|---|---|---|---|
| Windows x64 | `DropMill-<ver>-x86_64-pc-windows-msvc.zip` | `dropmill-gui.exe` | `dropmill.exe` |
| Linux x64 | `DropMill-<ver>-x86_64-unknown-linux-gnu.tar.gz` | `./dropmill-gui` | `./dropmill` |
| macOS Apple Silicon | `DropMill-<ver>-aarch64-apple-darwin.zip` | `DropMill.app` | `./dropmill` |

**FFmpeg 说明**：图片合成 PDF 无需任何外部依赖，开箱即用。视频工具需要本机安装 `ffmpeg` 和 `ffprobe`（置于 `PATH` 中，或在右上角「设置 → FFmpeg 安装目录」指定）。WebP 转换需要 FFmpeg 支持 `libwebp_anim` 或 `libwebp`。

### 快捷键

| 快捷键 | 操作 |
|---|---|
| `Ctrl+T` / `Ctrl+W` | 新建 / 关闭任务标签 |
| `Ctrl+Tab` | 切换任务标签 |
| `Ctrl+A` / `Delete` | 全选可见项 / 移除选中项 |
| `↑` / `↓`、`Shift+↑` / `↓` | 移动选择 / 扩展选择 |
| `Alt+↑` / `↓` | 上下移动调整文件顺序 |
| `F5` | 执行当前任务 |
| `Escape` | 关闭设置页、侧栏抽屉、预览或弹窗 |

## 命令行示例

```sh
dropmill image-to-pdf ./images -o book.pdf
dropmill video-concat a.mp4 b.mkv -o merged.mkv --codec h265
dropmill video-compress ./videos --size 720 --quality balanced
dropmill video-compress ./videos -o ./output --format mkv --codec h264 --crf 22
dropmill video-compress ./videos --format avi --codec mpeg4 --qscale 5
dropmill video-concat a.mov b.ts -o merged.ts --no-audio
dropmill video-to-webp a.mp4 --max-side 800 --fps 15
dropmill image-to-pdf --files-from pages.txt --dry-run --json
```

### 支持的视频容器与编码

| 封装格式 (`--format`) | 视频编码 (`--codec`) | 音频 (`--audio`) |
|---|---|---|
| `mp4`、`mkv`、`mov`、`ts` | `h264`、`h265` | `aac`、`none` |
| `avi` | `mpeg4` | `mp3`、`none` |

执行 `dropmill <子命令> --help` 查看完整参数。退出码：`0` 成功，`1` 执行或部分失败，`2` 参数错误，`130` 用户中断。

## 代码结构

```text
crates/
├── dropmill-i18n   # 基于 rust-i18n 的统一多语言资源（en.yml / zh-CN.yml）与一致性测试
├── dropmill-core   # 输入管理、自然排序、资源并发门控、取消与原子无覆盖提交
├── dropmill-media  # 可选媒体辅助层：EXIF 图片解码、ffprobe 解析、FFmpeg 进程管理与编码器探测
├── dropmill-tools  # 可扩展 Map/Reduce 工具注册表、参数模型、EffectiveDisplay、PlanSummary 与处理管线
├── dropmill-cli    # Clap 命令行入口、JSON 结构化输出与信号中断处理
└── dropmill-gui    # 模块化 GPUI 桌面端、交互边界测试与离屏截图回归套件
```

## 本地构建与测试

需要 Rust 2024（MSRV `1.88`）与 Cargo。Linux 系统依赖与 Windows `fxc.exe` 配置参见 [.github/workflows/ci.yml](.github/workflows/ci.yml)。

```sh
# 仅构建 CLI（无需桌面图形依赖）
cargo build --release --locked -p dropmill-cli

# 构建完整工作区
cargo build --workspace --release --locked

# 运行格式化、严格 Clippy 与全量测试（含 FFmpeg 媒体矩阵与 GUI 测试）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --features test-support --locked -- -D warnings
DROPMILL_MEDIA_TESTS=1 DROPMILL_SCREENSHOTS="$PWD/target/screenshots" \
  cargo test --workspace --features test-support --locked

# 生成精简便携发行包（位于 dist/）
python3 packaging/package.py
```

## 文档与社区

- [更新日志](CHANGELOG.md)
- [贡献指南](CONTRIBUTING.md)
- [开发与验收](docs/development.md)
- [新增工具指南](docs/tools.md)
- [构建与发布](docs/release.md)
- [安全策略](SECURITY.md)
- [行为准则](CODE_OF_CONDUCT.md)

## 许可证

DropMill 采用 [GNU General Public License v3.0 or later](LICENSE) 开源许可。发行包不内置 FFmpeg，请单独安装。
