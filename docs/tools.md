# 新增工具

以 `crates/dropmill-tools/src/image_to_pdf.rs` 为合成样例，单文件处理可参考 `video_to_webp.rs`。无媒体依赖的最简样例在 `examples.rs`，仅参与测试。

1. 在独立模块中定义 `Tool(&Definition { ... })`，在 `lib.rs` 声明模块并将工具常量加入 `TOOLS`。使用唯一的 kebab-case ID，Rust 模块使用 snake_case。名称、动作和说明分别提供简体中文与英文。图标为 GPUI Kit 的 SVG 名称。
2. 用 `InputSpec` 指定扩展名、依赖、预览能力和探测函数。探测失败要返回错误。非媒体输入可以返回 `Ok(None)`。类别独立于执行模型。Map 每个输入写一个结果，Reduce 按当前列表顺序生成一个产物。
3. 用 `Parameter` 声明键、标签、类型、默认值和高级分组。选择项、数字范围和默认值由 GUI 与 CLI 共用。参数解析集中在 `compile`，构造该工具专用的强类型 `Recipe`，在此检查互斥项和组合约束。避免与通用命令参数重名。工具无需定义不使用的媒体参数。
4. `table_spec` 包含文件名、适用的信息列和末尾状态列，附加列写在 `optional`。目录与输出路径由表格提供。用 `recommend` 提供输入统计，在 `plan` 写入实际参数、警告和预检信息。不要修改输入或创建最终文件。
5. 在 `execute` 中写入传入的临时文件，定期检查取消，用 `Phase`、`Event::Progress` 报告阶段和输入进度。外部进程使用媒体层的 `run`。返回成功前校验内容。通用执行器负责预留、同步、无覆盖提交、取消清理和 `Finished` 事件。用 `result_summary` 生成结果摘要。对外使用提交返回的最终路径。
6. 新封装格式维护在 `dropmill-media/src/formats.rs`。声明扩展名、复用器、视频编码集合、音频编码与封装选项。补充试编码、直接转换、双片段合并、逐帧解码和无效组合测试。自动编码器可以退回软件实现，显式选择失败时返回错误。

运行 `cargo test -p dropmill-tools --locked` 验证基础契约，再按[开发指南](development.md)运行工作区测试。新工具应覆盖空输入、损坏输入、同名文件、取消清理和参数边界。
