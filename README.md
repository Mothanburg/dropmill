# DropMill

[![构建与测试](https://github.com/Mothanburg/dropmill/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Mothanburg/dropmill/actions/workflows/build.yml)

跨平台批量文件处理工具，支持图片合成 PDF、视频压缩、视频合并和 WebP 动图转换。提供简体中文和英文桌面界面与统一命令行，基于 Rust、GPUI 和 FFmpeg。

把一组扫描件拖进窗口，调整页序后生成 PDF。处理期间可以再开一个标签页压缩视频。每个任务有独立的文件列表、输出设置、进度和取消按钮。命令行与桌面端使用相同的默认值和处理逻辑。

[下载发行版](https://github.com/Mothanburg/dropmill/releases) · [查看构建产物](https://github.com/Mothanburg/dropmill/actions/workflows/build.yml) · [命令行示例](#命令行) · [开发指南](docs/development.md) · [构建与发布](docs/release.md)

## 下载

已发布的版本可以从 Releases 下载。首个版本发布前，请在 Actions 中选择一次成功的构建，在 Artifacts 里下载对应平台的压缩包。解压 Actions 下载包后，还需解压里面的发行包。

| 系统 | 构建产物 | 图形界面 | 命令行 |
|---|---|---|---|
| Windows x64 | `DropMill-windows-x64` | `dropmill-gui.exe` | `dropmill.exe` |
| Linux x64 | `DropMill-linux-x64` | `./dropmill-gui` | `./dropmill` |
| macOS Apple Silicon | `DropMill-macos-arm64` | `DropMill.app` | `./dropmill` |

## 快速开始

解压后双击桌面程序，或在解压目录打开终端执行命令。应用运行时无需 Python。

图片合成 PDF 可以直接使用。视频工具需要本机的 FFmpeg 和 ffprobe。将两者放在 PATH 中，或在右上角「设置」中选择包含这两个程序的目录。首次导入视频时会试编码并列出可用编码器。WebP 转换需要 FFmpeg 支持 libwebp_anim 或 libwebp。

1. 用鼠标选择工具，或用方向键选择并按 Enter。
2. 拖入文件或目录。默认只读取第一层。要读取子目录，请在「添加文件」下拉菜单中启用「递归导入子目录」。
3. 检查列表和右侧参数。可以拖动行调整顺序，按 Ctrl 或 Shift 多选。鼠标悬停可查看完整路径、预计参数和错误。在「筛选」中选择状态。筛选时不能调序，全选和删除只影响可见行。双击图片行可预览，右键菜单可查看详情或重试。
4. 合成工具可直接输入完整目标路径或使用另存为。逐个处理可选择源文件旁或指定目录。在窄窗口中，点击工具栏最右侧的面板按钮更改设置。确认输出路径并运行。可随时新建其他任务。取消会清理未提交的文件，保留已经完成的独立结果。

| 快捷键 | 操作 |
|---|---|
| Ctrl+T / Ctrl+W | 新建 / 关闭任务 |
| Ctrl+Tab | 切换任务 |
| Ctrl+A / Delete | 全选 / 移除选中项 |
| ↑ / ↓、Shift+↑ / ↓ | 移动选择、扩展选择 |
| Alt+↑ / ↓ | 移动当前文件 |
| F5 | 执行当前任务 |

全局设置可切换语言、外观及 FFmpeg 安装目录。设置文件位于系统配置目录下的 `DropMill/settings.json`，默认跟随系统语言和外观。工具参数、输入和处理记录仅保留在当前任务中。

## 工具与默认值

| 工具 | 行为 |
|---|---|
| 图片合成 PDF | 支持 JPEG、PNG、BMP、TIFF、WebP。按 EXIF 方向旋转，透明区域合成白色。按横竖图分别计算典型页宽，最高 2160 / 1440 px。JPEG 质量 60 / 75 / 88。 |
| 视频合并 | 从时长占优的方向推荐 16∶9 或 9∶16 画布，短边最高 1080，帧率最高 60。等比缩放并补边，无音轨片段按需补静音。默认 H.264、MP4、AAC。 |
| 视频压缩 | 默认 H.265、MP4、AAC，逐文件限制短边至 720，不放大。小文件重新编码后可能变大，此时保留两份文件并提示。 |
| 视频转动图 | 默认长边最高 1000、帧率最高 15、无限循环、无音频。WebP 质量 45 / 60 / 80。长视频可能产生较大的动图。 |

合成工具按列表顺序生成一个文件。首批有效输入决定初始目录和文件名，后续追加、排序或部分移除不会更改它。任何必要输入失败时取消整个产物。逐文件工具默认在源文件旁添加 `_processed`，也可使用公共目录并保留来源结构。单项失败不会影响其他文件，可单独重试。

已有同名文件会依次编号，例如 `book (2).pdf`。如果公共目录和来源相同，请使用非空后缀以免输出与输入重合。输出提交时会再次检查冲突，以最终结果路径为准。软件不提供强制覆盖。合并前请为中间片段预留磁盘空间。首版没有 HDR 色调映射、暂停、断点续跑或任务历史。

## 命令行

0.2.0 采用新的工具 ID。升级时请同步更新脚本中的子命令，旧名称不再接受。

| 输出格式 | 视频编码 | 音频 |
|---|---|---|
| `mp4`、`mkv`、`mov`、`ts` | `h264`、`h265` | `aac`、`none` |
| `avi` | `mpeg4` | `mp3`、`none` |

可用 `--audio none` 或 `--no-audio` 禁用音频。软件 H.264 / H.265 支持 `--crf 0..51` 和 `--preset`，AVI 支持 `--qscale 1..31`。指定 `--bitrate` 时单位为 kb/s，不能同时设置 CRF 或量化系数。合成文件缺少扩展名时自动补齐，指定扩展名和 `--format` 冲突时返回参数错误。

```sh
dropmill image-to-pdf ./images -o book.pdf
dropmill video-concat a.mp4 b.mkv -o merged.mkv --codec h265
dropmill video-compress ./videos --size 720 --quality balanced
dropmill video-compress ./videos -o ./output --format mkv --codec h264
dropmill video-compress ./videos --format mov --codec h264 --crf 22
dropmill video-compress ./videos --format avi --codec mpeg4 --qscale 5
dropmill video-concat a.mov b.ts -o merged.ts --audio none
dropmill video-to-webp a.mp4 b.mp4 --max-side 800 --fps 15
dropmill image-to-pdf --files-from pages.txt --dry-run --json
```

| 通用参数 | 含义 |
|---|---|
| `-o, --output` | 合成文件路径或批处理目录 |
| `-r, --recursive` | 递归读取，跳过子目录链接 |
| `--files-from PATH` | UTF-8 路径清单，每行一项。用 `-` 从标准输入读取，追加到命令行路径后。相对路径以工作目录为准。 |
| `--sort listed\|name\|path\|modified`、`--reverse` | 默认保留显式路径顺序，目录内部自然排序。可全局排序并反转。 |
| `-j, --jobs` | 请求并行度，受资源限制 |
| `--quality small\|balanced\|high` | 质量档位 |
| `-n, --dry-run` | 探测并预览计划，不写入产物 |
| `--ffmpeg-dir DIR` | 显式指定 FFmpeg 安装目录 |
| `--json`、`--quiet` | 机器可读结果、减少终端输出 |

使用 `dropmill <命令> --help` 查看工具参数。尺寸支持 `auto`、`original` 和像素数。视频合并的原始尺寸档使用主要方向的短边中位数，不设 1080 上限。压缩和动图帧率支持 `original`。视频编码可用 `--encoder libx264 --codec h264` 等组合手动选择。指定不可用的编码器时预检失败。

进度与诊断写入 stderr，结果写入 stdout。JSON 的 `plan.tool` 为子命令 ID，`plan.options` 记录参数，`plan.items` 按列表顺序排列，`results` 包含从零开始的索引、状态、实际路径、字节数、错误代码及消息。脚本应读取 `status` 和 `error_code`。预览状态为 `ready` 或 `invalid_input`，处理结果为 `success`、`partial`、`failed` 或 `cancelled`。退出码为 0 成功、1 执行或部分失败、2 参数错误、130 用户中断。

## 本地构建

使用 Rust 2024 和 Cargo。Linux 依赖列表见 [工作流](https://github.com/Mothanburg/dropmill/blob/main/.github/workflows/build.yml)。Windows 使用 MSVC 和包含 fxc 的 Windows SDK。桌面版使用 GPUI Kit 1.1。仅构建 CLI 可运行 `cargo build --release --locked -p dropmill-cli`。

```sh
cargo build --workspace --release --locked
cargo test --workspace --features test-support --locked
python3 packaging/package.py
```

最后一步仅用于发行打包，使用 Python 标准库生成本机压缩包、依赖清单与可用许可文件。产物位于 `dist/`。项目采用 [GPL-3.0-or-later](LICENSE)。发行前请核查第三方声明，并提供对应源码。FFmpeg 需另行安装。

更多内容见 [开发与验收指南](docs/development.md)。
