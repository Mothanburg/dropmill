# 构建与发布

[构建流水线](https://github.com/Mothanburg/dropmill/actions/workflows/build.yml) 在推送到 `main`、提交拉取请求或手动运行时构建三个原生包。在工作流页面选择具体运行记录，在 Artifacts 下载对应平台的压缩包。测试构建不会创建发行版。

| 构建产物 | Rust 编译目标 | 包内入口 |
|---|---|---|
| DropMill-windows-x64 | `x86_64-pc-windows-msvc` | `dropmill-gui.exe`、`dropmill.exe` |
| DropMill-linux-x64 | `x86_64-unknown-linux-gnu` | `dropmill-gui`、`dropmill` |
| DropMill-macos-arm64 | `aarch64-apple-darwin` | `DropMill.app`、`dropmill` |

每个平台都运行工作区测试与 GPUI 无桌面测试，随后编译 Release 包并解压检查。打包脚本核对架构、文档、许可证清单和 CLI 二进制内容，再从解压目录执行版本查询与四个子命令的帮助。Linux 另跑格式检查、Clippy 和 FFmpeg 媒体测试。macOS 包仅使用临时签名。

## 制作版本草稿

1. 更新根目录 Cargo.toml 中的工作区版本，刷新并提交 Cargo.lock。在 `main` 上检查三个构建任务均已通过。
2. 为目标提交创建 `v` 加工作区版本号的标签并推送，例如 `v0.1.0`。标签版本和工作区版本不一致时打包失败。
3. 工作流重新构建三个平台。全部通过后，汇总压缩包并生成 `SHA256SUMS`，在 [Releases](https://github.com/Mothanburg/dropmill/releases) 创建草稿。只有这个步骤需要仓库内容写权限。
4. 检查版本说明、源码、第三方许可证、签名和[真机验收清单](development.md#真机验收记录方法)。由维护者确认后发布。

## 校验下载

将下载的压缩包与同一版本的 `SHA256SUMS` 放在同一目录。计算压缩包的 SHA-256，与清单中同名文件对应的值比较。摘要不一致时请重新下载。

```powershell
Get-FileHash .\DropMill-*-windows-msvc.zip -Algorithm SHA256
```

```sh
# Linux
sha256sum DropMill-*-linux-gnu.tar.gz

# macOS
shasum -a 256 DropMill-*-apple-darwin.zip
```

## 常见问题

- **没有下载项**　查看具体运行记录的测试与打包日志。只有打包和解压检查成功的平台会上传产物。
- **视频工具无法启动**　发行包不内置 FFmpeg。确认 `ffmpeg -version` 和 `ffprobe -version` 均成功，或在界面选择安装目录。
- **硬件编码不可用**　让工具自动选择编码器，或使用 `--codec h264 --encoder libx264`。编码器列表以当前 FFmpeg 的试编码结果为准。
