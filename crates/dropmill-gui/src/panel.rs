use super::*;
use crate::view::{accent, button};
use gpui_kit::Focusable as _;
use gpui_kit::{Div, FontWeight, SharedString};

fn section(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .mt_2()
        .text_color(cx.theme().muted_foreground)
        .font_weight(FontWeight::MEDIUM)
        .child(title.into())
}
fn change(a: &mut Mill, f: impl FnOnce(&mut Settings)) {
    let t = a.active();
    if t.busy() {
        return;
    }
    f(t.settings.as_mut().unwrap());
    t.launch(Action::Update)
}
fn video(s: &mut Settings) -> &mut dropmill_tools::VideoOptions {
    match &mut s.options {
        ToolOptions::Compress(v) | ToolOptions::Merge { video: v, .. } => v,
        _ => unreachable!(),
    }
}
impl Mill {
    pub(super) fn edit(
        &mut self,
        field: Field,
        title: &str,
        value: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tab().busy() {
            return;
        }
        let input = cx.new(|cx| {
            let mut i = InputState::new(w, cx);
            i.set_value(value, w, cx);
            i
        });
        input.read(cx).focus_handle(cx).focus(w, cx);
        self.editing = Some(Edit {
            field,
            input,
            title: title.into(),
        })
    }
    pub fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        self.focus.focus(w, cx);
        let text = edit.input.read(cx).value().to_string();
        let t = self.active();
        if t.busy() {
            return;
        }
        let mut s = t.settings.clone().unwrap();
        let result = (|| -> anyhow::Result<()> {
            match edit.field {
                Field::Name => {
                    anyhow::ensure!(
                        text.is_empty() || dropmill_core::valid_name(&text),
                        "文件名无效"
                    );
                    s.output.name = (!text.is_empty()).then_some(text)
                }
                Field::Suffix => {
                    anyhow::ensure!(
                        dropmill_core::valid_name(&text)
                            || (text.is_empty() && s.output.dir.is_some()),
                        "请输入有效后缀"
                    );
                    if s.output.dir.is_some() {
                        t.common = text.clone()
                    } else {
                        t.beside = text.clone()
                    }
                    s.output.suffix = Some(text)
                }
                Field::Size => s.size = Size::Pixels(text.parse()?),
                Field::Fps => s.rate = Rate::Fps(text.parse()?),
                Field::Quality => match &mut s.options {
                    ToolOptions::Pdf { jpeg } | ToolOptions::Webp { quality: jpeg, .. } => {
                        *jpeg = Some(text.parse()?)
                    }
                    _ => {}
                },
                Field::Loop => {
                    if let ToolOptions::Webp { loops, .. } = &mut s.options {
                        *loops = text.parse()?
                    }
                }
                Field::Crf => {
                    video(&mut s).crf = if text.is_empty() {
                        None
                    } else {
                        Some(text.parse()?)
                    }
                }
            }
            s.validate()
        })();
        match result {
            Ok(()) => {
                t.settings = Some(s);
                t.launch(Action::Update)
            }
            Err(e) => t.message = format!("输入无效 · {e}"),
        }
    }
    pub fn panel(&self, cx: &Context<Self>) -> Div {
        let t = self.tab();
        let s = t.settings.as_ref().unwrap();
        let tool = s.tool();
        let first = t.plan.as_ref().and_then(|p| p.items.first());
        let mut p = v_flex()
            .id(("panel", t.id))
            .overflow_y_scroll()
            .size_full()
            .p_4()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("输出设置"));
        let dir = s.output.dir.as_ref();
        if tool.map() {
            let suffix = if dir.is_some() {
                t.common.clone()
            } else {
                t.beside.clone()
            };
            p = p
                .child(
                    h_flex()
                        .gap_1()
                        .child(button(
                            "beside",
                            "源文件旁",
                            dir.is_none(),
                            cx,
                            |a, _, _| {
                                let suffix = a.tab().beside.clone();
                                change(a, |s| {
                                    s.output.dir = None;
                                    s.output.suffix = Some(suffix);
                                    s.output.preserve = false
                                })
                            },
                        ))
                        .child(button(
                            "common",
                            "指定目录",
                            dir.is_some(),
                            cx,
                            |a, w, cx| {
                                let tab = a.tab();
                                if tab.busy() {
                                    return;
                                }
                                if let Some(last) = tab.directory.clone()
                                    && tab.settings.as_ref().unwrap().output.dir.is_none()
                                {
                                    let suffix = tab.common.clone();
                                    change(a, |s| {
                                        s.output.dir = Some(last);
                                        s.output.suffix = Some(suffix)
                                    })
                                } else {
                                    a.pick(Picker::Output, w, cx)
                                }
                            },
                        )),
                )
                .child(
                    button(
                        "suffix",
                        format!("名称后缀   {suffix}"),
                        false,
                        cx,
                        move |a, w, cx| a.edit(Field::Suffix, "名称后缀", suffix.clone(), w, cx),
                    )
                    .truncate(),
                );
            if dir.is_some() {
                p = p.child(button(
                    "preserve",
                    if s.output.preserve {
                        "✓ 保留目录结构"
                    } else {
                        "目录结构 · 平铺"
                    },
                    false,
                    cx,
                    |a, _, _| change(a, |s| s.output.preserve = !s.output.preserve),
                ))
            }
        } else {
            let name = s.output.name.clone().unwrap_or_default();
            let name_label = if name.is_empty() {
                t.inputs
                    .origin
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map_or("自动".into(), |n| n.to_string_lossy().to_string())
            } else {
                name.clone()
            };
            p = p
                .child(button(
                    "dest",
                    "选择输出目录",
                    false,
                    cx,
                    |a, w, cx| {
                        if !a.tab().busy() {
                            a.pick(Picker::Output, w, cx)
                        }
                    },
                ))
                .child(
                    button(
                        "name",
                        format!("文件名   {name_label}.{}", s.extension()),
                        false,
                        cx,
                        move |a, w, cx| {
                            a.edit(
                                Field::Name,
                                "文件名（不含扩展名，留空自动）",
                                name.clone(),
                                w,
                                cx,
                            )
                        },
                    )
                    .truncate(),
                )
        }
        if !tool.map() && dir.is_some() {
            p = p.child(button(
                "auto-dir",
                "恢复来源目录",
                false,
                cx,
                |a, _, _| change(a, |s| s.output.dir = None),
            ));
        }
        if let Some(path) = dir.or(t.inputs.origin.as_ref().filter(|_| !tool.map())) {
            p = p.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(path.display().to_string()),
            )
        }
        if let Some(item) = first {
            let path = t
                .rows
                .first()
                .and_then(|r| r.result.as_ref()?.output.as_ref())
                .unwrap_or(&item.output);
            let label = if tool.map() { "首项" } else { "输出" };
            let preview = format!("{label} · {}", path.display());
            p = p.child(div().text_xs().text_color(accent(cx)).child(preview));
        }
        if let Some(v) = s.video() {
            let mut choices = h_flex().gap_1();
            for (value, label) in [
                ("mp4", "MP4"),
                ("mkv", "MKV"),
                ("h264", "H.264"),
                ("h265", "H.265"),
            ] {
                choices = choices.child(button(
                    value,
                    label,
                    v.format == value || v.codec == value,
                    cx,
                    move |a, _, _| {
                        change(a, |s| {
                            let v = video(s);
                            if value.starts_with('h') {
                                v.codec = value.into();
                                v.encoder = "auto".into()
                            } else {
                                v.format = value.into()
                            }
                        })
                    },
                ))
            }
            p = p.child(section("容器与编码", cx)).child(choices)
        }
        if let ToolOptions::Merge { portrait, .. } = s.options {
            let mut choices = h_flex().gap_1();
            for (name, value) in [
                ("自动方向", None),
                ("横屏", Some(false)),
                ("竖屏", Some(true)),
            ] {
                choices =
                    choices.child(button(name, name, portrait == value, cx, move |a, _, _| {
                        change(a, |s| {
                            if let ToolOptions::Merge { portrait, .. } = &mut s.options {
                                *portrait = value
                            }
                        })
                    }))
            }
            p = p.child(choices)
        }
        let label = match tool {
            Tool::Im2pdf => "页面宽度",
            Tool::Vzip => "短边上限",
            Tool::Vcat => "画布",
            Tool::V2webp => "长边上限",
        };
        let actual = first.map_or(String::new(), |item| {
            format!(" · {}×{}", item.width, item.height)
        });
        let mut sizes = h_flex().flex_wrap().gap_1();
        for n in [0, 1, 480, 720, 1080, 1440, 2160] {
            let (value, text) = match n {
                0 => (Size::Auto, "自动".into()),
                1 => (Size::Original, "原始".into()),
                _ => (Size::Pixels(n), n.to_string()),
            };
            sizes = sizes.child(button(
                format!("size{n}"),
                text,
                value == s.size,
                cx,
                move |a, _, _| change(a, |s| s.size = value),
            ))
        }
        p = p
            .child(section(format!("{label}{actual}"), cx))
            .child(
                sizes.child(button("custom", "自定义", false, cx, |a, w, cx| {
                    a.edit(Field::Size, "像素尺寸", String::new(), w, cx)
                })),
            );
        let mut qualities = h_flex().gap_1();
        for (name, value) in [
            ("小体积", Quality::Small),
            ("均衡", Quality::Balanced),
            ("高清", Quality::High),
        ] {
            qualities = qualities.child(button(
                name,
                name,
                s.quality == value,
                cx,
                move |a, _, _| {
                    change(a, |s| {
                        s.quality = value;
                        match &mut s.options {
                            ToolOptions::Pdf { jpeg } | ToolOptions::Webp { quality: jpeg, .. } => {
                                *jpeg = None
                            }
                            _ => video(s).crf = None,
                        }
                    })
                },
            ))
        }
        p = p.child(section("质量", cx)).child(qualities);
        p = p.child(button(
            "advanced",
            if t.advanced {
                "▾ 高级设置"
            } else {
                "▸ 高级设置"
            },
            false,
            cx,
            |a, _, _| a.active().advanced = !a.tab().advanced,
        ));
        if t.advanced {
            if tool != Tool::Im2pdf {
                let mut rates = h_flex().gap_1().child(button(
                    "auto-fps",
                    "自动",
                    s.rate == Rate::Auto,
                    cx,
                    |a, _, _| change(a, |s| s.rate = Rate::Auto),
                ));
                if tool != Tool::Vcat {
                    rates = rates.child(button(
                        "original",
                        "原始",
                        s.rate == Rate::Original,
                        cx,
                        |a, _, _| change(a, |s| s.rate = Rate::Original),
                    ))
                }
                p = p
                    .child(section(
                        format!(
                            "帧率 · {:.2} fps",
                            first.and_then(|x| x.fps).unwrap_or_default()
                        ),
                        cx,
                    ))
                    .child(rates.child(button(
                        "fps",
                        "自定义",
                        matches!(s.rate, Rate::Fps(_)),
                        cx,
                        |a, w, cx| a.edit(Field::Fps, "指定帧率", String::new(), w, cx),
                    )))
            }
            if let Some(v) = s.video() {
                p = p.child(button(
                    "audio",
                    if v.audio {
                        "音频 · AAC"
                    } else {
                        "音频 · 移除"
                    },
                    false,
                    cx,
                    |a, _, _| {
                        change(a, |s| {
                            let v = video(s);
                            v.audio = !v.audio
                        })
                    },
                ));
                let mut enc = h_flex().gap_1().flex_wrap();
                for name in std::iter::once("auto".to_owned())
                    .chain(t.plan.iter().flat_map(|p| p.available.iter().cloned()))
                {
                    enc = enc.child(button(
                        format!("enc{name}"),
                        if name == "auto" {
                            "自动".into()
                        } else {
                            name.clone()
                        },
                        v.encoder == name,
                        cx,
                        move |a, _, _| change(a, |s| video(s).encoder = name.clone()),
                    ))
                }
                p = p
                    .child(section(
                        format!(
                            "编码器 · {}",
                            t.plan.as_ref().map_or("待检测", |p| p.encoder.as_str())
                        ),
                        cx,
                    ))
                    .child(enc)
                    .child(button(
                        "crf",
                        format!(
                            "CRF · {}",
                            v.crf.map_or_else(
                                || first
                                    .and_then(|i| i.encoding.as_ref()?.crf)
                                    .map_or("自动".into(), |n| format!("自动 · {n}")),
                                |n| n.to_string()
                            )
                        ),
                        false,
                        cx,
                        |a, w, cx| {
                            a.edit(
                                Field::Crf,
                                "软件编码 CRF 0–51，留空自动",
                                String::new(),
                                w,
                                cx,
                            )
                        },
                    ));
                let mut presets = h_flex().gap_1();
                for preset in ["fast", "medium", "slow"] {
                    presets = presets.child(button(
                        preset,
                        preset,
                        v.preset == preset,
                        cx,
                        move |a, _, _| change(a, |s| video(s).preset = preset.into()),
                    ))
                }
                p = p.child(presets);
            } else {
                p = p.child(button(
                    "q",
                    format!("自定义质量 · {}", s.image_quality().unwrap()),
                    false,
                    cx,
                    |a, w, cx| a.edit(Field::Quality, "质量 1–100", String::new(), w, cx),
                ));
                if let ToolOptions::Webp {
                    loops, ref preset, ..
                } = s.options
                {
                    p = p.child(button(
                        "loop",
                        format!("循环次数 · {loops}"),
                        false,
                        cx,
                        |a, w, cx| a.edit(Field::Loop, "循环次数（0 无限）", "0".into(), w, cx),
                    ));
                    let mut presets = h_flex().gap_1().flex_wrap();
                    for value in ["default", "picture", "photo", "drawing", "icon", "text"] {
                        presets = presets.child(button(
                            value,
                            value,
                            preset == value,
                            cx,
                            move |a, _, _| {
                                change(a, |s| {
                                    if let ToolOptions::Webp { preset, .. } = &mut s.options {
                                        *preset = value.into()
                                    }
                                })
                            },
                        ))
                    }
                    p = p.child(presets);
                }
            }
        }
        p = p.child(button(
            "reset",
            "↺ 恢复自动推荐",
            false,
            cx,
            |a, _, _| {
                change(a, |s| {
                    let mut fresh = Settings::new(s.tool());
                    fresh.media = s.media.clone();
                    fresh.output = s.output.clone();
                    *s = fresh;
                })
            },
        ));
        div()
            .h_full()
            .w(px(300.))
            .flex_none()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(p)
    }
}
