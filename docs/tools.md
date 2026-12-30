# Adding a New Tool

DropMill is designed as a general-purpose workbench for any local file-processing task that fits **Map** (1 input → 1 output, parallelized per file) or **Reduce** (N ordered inputs → 1 combined output)—including documents, archives, images, audio, video, or structured text/data conversions. `dropmill-core`, `dropmill-cli`, and `dropmill-gui` are tool-agnostic, and `dropmill-media` / FFmpeg is optional.

Use `crates/dropmill-tools/src/image_to_pdf.rs` as the reference **Reduce** tool, `crates/dropmill-tools/src/video_to_webp.rs` as the reference **Map** tool, and `crates/dropmill-tools/src/examples.rs` for minimal non-media test fixtures.

1. **Define the tool module**: Create a `snake_case` module under `crates/dropmill-tools/src/`, define `pub const MY_TOOL: Tool = Tool(&Definition { ... })` with a unique `kebab-case` `id`, and register it in `TOOLS` in `crates/dropmill-tools/src/lib.rs`.
2. **Add localization keys**: Never hardcode copy in Rust source files. Add `tools.<id>.{title,description,action}` and any new `params.*` / `options.*` / `errors.*` keys to both `crates/dropmill-i18n/locales/en.yml` and `crates/dropmill-i18n/locales/zh-CN.yml`. Verify with `cargo test -p dropmill-i18n`.
3. **Declare `InputSpec` & `Parameter`s**: Specify accepted extensions, FFmpeg dependency, preview capability, and probe function. Share parameter keys, defaults, ranges, and `advanced` grouping across GUI and CLI via `parameter_spec`. Validate cross-field constraints in `compile`.
4. **Implement `EffectiveDisplay` & `PlanSummary`**: Update `Settings::effective_display` in `crates/dropmill-tools/src/registry.rs` for any tool-specific derived defaults or inferred values, and populate `ExecutionPlan::summary` for non-parameter batch diagnostics.
5. **Implement `Recipe::plan` and `Recipe::execute`**:
   - `plan` performs read-only probing, target sizing, and encoder discovery—never writes final outputs.
   - `execute` writes into the provided `NamedTempFile`, checks `task.cancel`, reports `Phase` and `Event::Progress`, verifies the output before returning `Ok(())`, and lets the shared executor handle reservation, atomic no-clobber commit, and cancellation cleanup.
6. **Add tests**: Cover empty/corrupt inputs, duplicate filenames, cancellation cleanup, parameter bounds, `EffectiveDisplay` transitions, and CLI `--dry-run --json`. Run the full local quality gate in [development.md](development.md).
