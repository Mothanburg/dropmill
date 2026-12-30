use super::*;
use gpui_kit::{Div, FontWeight, Hsla, MouseButton, SharedString, Stateful, relative, rgb};
use std::ops::Range;

pub(super) fn accent(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        rgb(0x55d4bd).into()
    } else {
        rgb(0x067d71).into()
    }
}
fn bg(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        rgb(0x171b21).into()
    } else {
        rgb(0xf4f6f8).into()
    }
}
pub(super) fn button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    primary: bool,
    cx: &Context<Mill>,
    f: impl Fn(&mut Mill, &mut Window, &mut Context<Mill>) + 'static,
) -> Stateful<Div> {
    let normal = if primary {
        rgb(0x087f72).into()
    } else {
        cx.theme().secondary
    };
    let hover = if primary {
        rgb(0x09685f).into()
    } else {
        accent(cx).opacity(0.14)
    };
    h_flex()
        .id(id.into())
        .cursor_pointer()
        .h(px(31.))
        .flex_none()
        .px_2()
        .gap_1()
        .justify_center()
        .rounded_md()
        .bg(normal)
        .text_color(if primary {
            rgb(0xffffff).into()
        } else {
            cx.theme().foreground
        })
        .text_sm()
        .child(text.into())
        .hover(move |s| s.bg(hover))
        .on_click(cx.listener(move |a, _, w, cx| {
            cx.stop_propagation();
            f(a, w, cx);
            cx.notify()
        }))
}
struct Drag(String);
impl Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(cx.theme().background)
            .text_color(accent(cx))
            .child(self.0.clone())
    }
}
#[derive(Clone)]
struct DragTab(usize);
#[derive(Clone)]
struct DragFile(usize, usize);
fn bytes(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.2} GB", n as f64 / 1073741824.)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / 1048576.)
    } else {
        format!("{:.1} KB", n as f64 / 1024.)
    }
}
fn clock(s: f64) -> String {
    let t = s as u64;
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}
fn status(s: Status) -> &'static str {
    match s {
        Status::Success => "✓ 完成",
        Status::Partial => "! 部分失败",
        Status::Failed => "! 失败",
        Status::Cancelled => "■ 已取消",
    }
}
fn bar(p: f64, cx: &App) -> Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(cx.theme().border)
        .child(
            div()
                .h_full()
                .w(relative(p as f32))
                .rounded_full()
                .bg(rgb(0x3285e7)),
        )
}
impl Mill {
    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let mut line = h_flex()
            .id("tabs")
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .gap_1();
        for (i, t) in self.tabs.iter().enumerate() {
            let mut label = t
                .tool()
                .map_or("新任务", |k| k.descriptor().title)
                .to_owned();
            if self.tabs.iter().filter(|x| x.tool() == t.tool()).count() > 1 {
                label.push_str(&format!(
                    " {}",
                    self.tabs[..=i]
                        .iter()
                        .filter(|x| x.tool() == t.tool())
                        .count()
                ))
            }
            if t.busy() {
                label.push_str(
                    &t.fraction()
                        .map_or_else(|| " …".into(), |p| format!(" {:.0}%", p * 100.)),
                )
            } else if let Some(s) = t.status {
                label.push(' ');
                label.push_str(status(s))
            }
            let id = t.id;
            let tip = label.clone();
            let tab = h_flex()
                .id(("tab", id))
                .flex_none()
                .cursor_pointer()
                .h(px(36.))
                .px_2()
                .gap_2()
                .rounded_md()
                .bg(if i == self.current {
                    cx.theme().background
                } else {
                    bg(cx)
                })
                .text_color(if i == self.current {
                    accent(cx)
                } else {
                    cx.theme().muted_foreground
                })
                .child(label)
                .child(
                    button(format!("close{id}"), "×", false, cx, move |a, w, cx| {
                        a.close(id, false, w, cx)
                    })
                    .px_1()
                    .h(px(20.)),
                )
                .on_click(cx.listener(move |a, _, _, cx| {
                    a.current = i;
                    cx.notify()
                }))
                .on_drag(DragTab(i), move |_, _, _, cx| cx.new(|_| Drag(tip.clone())))
                .on_drop(cx.listener(move |a, d: &DragTab, _, cx| {
                    if d.0 < a.tabs.len() {
                        let t = a.tabs.remove(d.0);
                        a.tabs.insert(i, t);
                        a.current = i;
                        cx.notify()
                    }
                }));
            line = line.child(tab);
        }
        h_flex()
            .bg(bg(cx))
            .h(px(52.))
            .px_3()
            .gap_2()
            .flex_none()
            .child(line.child(button("new", "＋", false, cx, |a, _, _| a.add())))
            .child(button("settings", "⚙  FFmpeg", false, cx, |a, w, cx| {
                a.pick(Picker::Ffmpeg, w, cx)
            }))
    }
    fn home(&self, cx: &mut Context<Self>) -> Div {
        let mut grid = v_flex().w_full().max_w(px(770.)).gap_4().p_6().child(
            h_flex()
                .gap_3()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child("DropMill"),
                )
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("选择工具，开始新任务"),
                ),
        );
        for (group, title) in ["逐个处理", "合成处理"].into_iter().enumerate() {
            let mut row = h_flex().gap_4();
            for (i, tool) in TOOLS.into_iter().enumerate().skip(group * 2).take(2) {
                let d = tool.descriptor();
                let tint = accent(cx);
                let selected = i == self.tab().highlight;
                row = row.child(
                    h_flex()
                        .id(("tool", i))
                        .flex_1()
                        .gap_4()
                        .rounded_xl()
                        .cursor_pointer()
                        .h(px(108.))
                        .px_5()
                        .border_1()
                        .border_color(if selected { tint } else { cx.theme().border })
                        .bg(cx.theme().background)
                        .hover(move |s| s.border_color(tint).bg(tint.opacity(0.07)))
                        .child(
                            h_flex()
                                .size(px(46.))
                                .justify_center()
                                .rounded_lg()
                                .text_3xl()
                                .text_color(tint)
                                .bg(tint.opacity(0.10))
                                .child(d.icon),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(d.title),
                                )
                                .child(
                                    div()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(d.description),
                                ),
                        )
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.choose(tool);
                            cx.notify()
                        })),
                );
            }
            grid = grid
                .child(div().mt_2().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(row)
        }
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .bg(bg(cx))
            .child(grid)
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("方向键选择   ·   Enter 打开   ·   Ctrl + T 新建任务"),
            )
    }
    fn row(&self, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.tab();
        let id = t.id;
        let tool = t.tool().unwrap();
        let input = &t.inputs.files[i];
        let r = &t.rows[i];
        let source = t.sources.get(i);
        let info = source.and_then(|s| s.info.as_ref());
        let item = t.plan.as_ref().and_then(|p| p.items.get(i));
        let src = input.path.clone();
        let folder = src.parent().unwrap().to_owned();
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        let target = r.result.as_ref().and_then(|r| r.output.clone());
        let props = info.map_or_else(
            || "—".into(),
            |m| match tool {
                Tool::Im2pdf => format!(
                    "{}×{} · {}",
                    m.width,
                    m.height,
                    if m.horizontal() { "横向" } else { "竖向" }
                ),
                Tool::Vcat => format!(
                    "{}×{} · {} · {}",
                    m.width,
                    m.height,
                    if m.audio { "有声" } else { "无声" },
                    clock(r.elapsed)
                ),
                Tool::Vzip => format!("{}×{} · {}", m.width, m.height, m.codec),
                Tool::V2webp => format!(
                    "{}×{} → {}",
                    m.width,
                    m.height,
                    item.map_or(String::new(), |x| format!(
                        "{}×{} {:.1}fps",
                        x.width,
                        x.height,
                        x.fps.unwrap_or(0.)
                    ))
                ),
            },
        );
        let error = source.and_then(|s| s.error.as_deref());
        let warning = item.and_then(|v| v.warning.as_deref());
        let detail = r
            .result
            .as_ref()
            .map(|r| r.message.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| error.or(warning).map(String::from))
            .unwrap_or_default();
        let (label, color) = if let Some(s) = r.status() {
            (
                status(s).to_owned(),
                match s {
                    Status::Success if detail.starts_with('⚠') => cx.theme().warning,
                    Status::Success => cx.theme().success,
                    Status::Cancelled => cx.theme().muted_foreground,
                    _ => cx.theme().danger,
                },
            )
        } else if error.is_some() || r.phase == "失败" {
            ("! 异常".into(), cx.theme().danger)
        } else if let Some(p) = r.progress {
            (format!("◉ {:.0}%", p * 100.), rgb(0x3285e7).into())
        } else if !r.phase.is_empty() {
            (format!("◌ {}", r.phase), rgb(0x3285e7).into())
        } else if warning.is_some() {
            ("⚠ 提示".into(), cx.theme().warning)
        } else {
            (
                if t.running() || info.is_none() {
                    "○ 等待"
                } else {
                    "● 就绪"
                }
                .to_owned(),
                cx.theme().muted_foreground,
            )
        };
        let path = target
            .as_ref()
            .or_else(|| item.map(|i| &i.output))
            .map_or(String::new(), |p| p.display().to_string());
        let tooltip = format!(
            "{}\n{}\n{}\n{}\n{}",
            src.display(),
            props,
            info.map_or(String::new(), |m| format!(
                "{} · {:.2} fps · {:.2} s · 方向 {}",
                m.codec,
                m.fps.unwrap_or_default(),
                m.seconds.unwrap_or_default(),
                m.orientation
            )),
            item.map_or(String::new(), |x| format!(
                "→ {}×{} · {}\n{}",
                x.width,
                x.height,
                t.plan.as_ref().unwrap().encoder,
                path
            )),
            detail
        );
        let tint = accent(cx);
        let normal = if t.selected.contains(&i) {
            tint.opacity(0.12)
        } else if color == cx.theme().danger {
            color.opacity(0.07)
        } else {
            cx.theme().background
        };
        let mut actions = h_flex().gap_1().child(button(
            format!("loc{i}"),
            "↗",
            false,
            cx,
            move |_, _, _| {
                let _ = open::that_detached(&folder);
            },
        ));
        if let Some(p) = target {
            actions = actions.child(button(
                format!("out{i}"),
                "打开",
                false,
                cx,
                move |_, _, _| {
                    let _ = open::that_detached(&p);
                },
            ))
        } else if tool == Tool::Im2pdf {
            actions = actions.child(button(
                format!("see{i}"),
                "预览",
                false,
                cx,
                move |a, _, cx| a.show(src.clone(), cx),
            ))
        }
        if error.is_some() || r.status() == Some(Status::Failed) {
            let reason = detail.clone();
            actions = actions.child(button(
                format!("err{i}"),
                "详情",
                false,
                cx,
                move |_, w, cx| {
                    let _answer = w.prompt(
                        PromptLevel::Warning,
                        "处理失败",
                        Some(&reason),
                        &["关闭"],
                        cx,
                    );
                },
            ));
        }
        if r.status() == Some(Status::Failed) && !t.busy() {
            actions = actions.child(button(
                format!("retry{i}"),
                "重试",
                false,
                cx,
                move |a, _, _| {
                    a.active().launch(if tool.map() {
                        Action::Retry(vec![i])
                    } else {
                        Action::Run
                    })
                },
            ))
        }
        if !t.busy() {
            actions = actions.child(button(
                format!("del{i}"),
                "×",
                false,
                cx,
                move |a, _, _| a.active().remove(&[i].into()),
            ))
        }
        let aux = if !detail.is_empty() {
            detail
        } else if let Some(o) = &r.result {
            bytes(o.bytes)
        } else {
            format!(
                "{} {}",
                bytes(input.bytes),
                info.and_then(|m| m.seconds).map(clock).unwrap_or_default()
            )
        };
        let mut state = v_flex()
            .w(px(120.))
            .gap_1()
            .child(div().text_color(color).child(label))
            .child(div().text_xs().truncate().child(aux));
        if let Some(p) = r.progress
            && r.result.is_none()
        {
            state = state.child(bar(p, cx))
        }
        let drag = name.clone();
        h_flex()
            .id(("file", i))
            .h(px(70.))
            .px_3()
            .gap_3()
            .bg(normal)
            .border_b_1()
            .border_color(cx.theme().border)
            .hover(move |s| s.bg(tint.opacity(0.08)))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child((i + 1).to_string()),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{props} · {}",
                                input.path.parent().unwrap().display()
                            )),
                    ),
            )
            .child(state)
            .child(actions)
            .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
            .on_click(cx.listener(move |a, e: &ClickEvent, _, cx| {
                let set = &mut a.active().selected;
                if e.modifiers().shift
                    && let Some(&start) = set.first()
                {
                    set.extend(start.min(i)..=start.max(i))
                } else if e.modifiers().control || e.modifiers().platform {
                    if !set.insert(i) {
                        set.remove(&i);
                    }
                } else {
                    *set = [i].into()
                }
                cx.notify()
            }))
            .on_drag(DragFile(id, i), move |_, _, _, cx| {
                cx.new(|_| Drag(drag.clone()))
            })
            .on_drop(cx.listener(move |a, d: &DragFile, _, cx| {
                let tab = a.active();
                if tab.id == d.0 && !tab.busy() && d.1 < tab.rows.len() {
                    let file = tab.inputs.files.remove(d.1);
                    tab.inputs.files.insert(i, file);
                    tab.selected.clear();
                    tab.launch(Action::Update);
                    cx.notify();
                }
            }))
    }
    fn workspace(&self, cx: &mut Context<Self>) -> Div {
        let t = self.tab();
        let tool = t.tool().unwrap();
        let id = t.id;
        let n = t.inputs.files.len();
        let size = bytes(t.inputs.files.iter().map(|f| f.bytes).sum());
        let secs = clock(
            t.sources
                .iter()
                .filter_map(|s| s.info.as_ref()?.seconds)
                .sum(),
        );
        let mut tools = h_flex().gap_1().flex_wrap();
        if !t.busy() {
            tools = tools
                .child(button("file", "＋ 文件", false, cx, |a, w, cx| {
                    a.pick(Picker::Files, w, cx)
                }))
                .child(button("dir", "目录", false, cx, |a, w, cx| {
                    a.pick(Picker::Folders, w, cx)
                }))
                .child(button(
                    "recursive",
                    if t.recursive { "✓ 递归" } else { "递归" },
                    t.recursive,
                    cx,
                    |a, _, _| a.active().recursive = !a.tab().recursive,
                ));
            if n > 0 {
                for (key, sort) in [
                    ("名称", Sort::Name),
                    ("路径", Sort::Path),
                    ("时间", Sort::Modified),
                    ("反转", Sort::Listed),
                ] {
                    tools = tools.child(button(key, key, false, cx, move |a, _, _| {
                        let t = a.active();
                        if sort == Sort::Listed {
                            t.inputs.files.reverse()
                        } else {
                            t.inputs.sort(sort)
                        }
                        t.selected.clear();
                        t.launch(Action::Update)
                    }));
                }
                tools = tools.child(button("clear", "清空", false, cx, |a, w, cx| {
                    a.confirm("清空输入列表？", w, cx, |a, _| {
                        let t = a.active();
                        if !t.busy() {
                            t.inputs = Inputs::default();
                            t.selected.clear();
                            t.notices.clear();
                            t.launch(Action::Update)
                        }
                    })
                }));
            }
        }
        let filter = t.filter;
        tools = tools.child(button(
            "filter",
            ["全部 ▾", "处理中 ▾", "成功 ▾", "失败 ▾"][filter],
            false,
            cx,
            |a, _, _| a.active().filter = (a.tab().filter + 1) % 4,
        ));
        let head = h_flex()
            .gap_2()
            .child(button("home", "‹", false, cx, move |a, w, cx| {
                a.close(id, true, w, cx)
            }))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tool.descriptor().title),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{n} 个文件 · {size} · {secs}")),
            )
            .child(button(
                "collapse",
                if t.collapsed {
                    "展开参数"
                } else {
                    "收起参数"
                },
                false,
                cx,
                |a, _, _| a.active().collapsed = !a.tab().collapsed,
            ));
        let mut list = v_flex()
            .id("drop")
            .min_h_0()
            .flex_1()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .overflow_hidden()
            .on_drop(cx.listener(|a, paths: &ExternalPaths, _, cx| {
                a.active().launch(Action::Import(paths.0.to_vec()));
                cx.notify()
            }));
        if n == 0 {
            list = list
                .items_center()
                .justify_center()
                .gap_3()
                .bg(bg(cx))
                .child(div().text_3xl().text_color(accent(cx)).child("↓"))
                .child(div().text_lg().child(if t.busy() {
                    "正在读取文件…"
                } else {
                    "拖放文件或目录到这里"
                }))
                .child(
                    div()
                        .px_6()
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(tool.descriptor().extensions.join("  ")),
                );
        } else {
            let visible: Vec<_> = t
                .rows
                .iter()
                .enumerate()
                .filter(|(i, r)| match filter {
                    1 => !r.phase.is_empty() && r.result.is_none(),
                    2 => r.status() == Some(Status::Success),
                    3 => {
                        r.status() == Some(Status::Failed)
                            || t.sources.get(*i).is_some_and(|m| m.error.is_some())
                    }
                    _ => true,
                })
                .map(|(i, _)| i)
                .collect();
            list = list.child(
                uniform_list(
                    ("files", id),
                    visible.len(),
                    cx.processor(move |a, range: Range<usize>, _, cx| {
                        range
                            .filter_map(|n| visible.get(n))
                            .filter(|&&i| i < a.tab().rows.len())
                            .map(|&i| a.row(i, cx))
                            .collect()
                    }),
                )
                .size_full(),
            )
        }
        let mut area = v_flex()
            .p_4()
            .gap_3()
            .flex_1()
            .min_w_0()
            .child(head)
            .child(tools)
            .child(list);
        if !t.message.is_empty() || !t.notices.is_empty() {
            area = area.child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().truncate().child(t.message.clone()))
                    .child(button("details", "详情", false, cx, |a, w, cx| {
                        let text = a
                            .tab()
                            .notices
                            .iter()
                            .map(|n| format!("{} · {}", n.path.display(), n.reason))
                            .collect::<Vec<_>>()
                            .join("\n");
                        let _answer = w.prompt(
                            PromptLevel::Info,
                            &a.tab().message,
                            Some(&text),
                            &["关闭"],
                            cx,
                        );
                    })),
            );
        }
        let mut body = h_flex().items_stretch().flex_1().min_h_0().child(area);
        if !t.collapsed {
            body = body.child(self.panel(cx))
        }
        let mut footer = h_flex()
            .h(px(64.))
            .px_4()
            .gap_3()
            .border_t_1()
            .border_color(cx.theme().border);
        let done = t
            .rows
            .iter()
            .filter(|r| r.status() == Some(Status::Success))
            .count();
        let failed: Vec<_> = t
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.status() == Some(Status::Failed))
            .map(|(i, _)| i)
            .collect();
        let label = if t.busy() {
            format!(
                "{} {} · {}s",
                if t.fraction().is_none() {
                    ["◐", "◓", "◑", "◒"][t.spin()]
                } else {
                    ""
                },
                t.phase,
                t.elapsed()
            )
        } else {
            t.status.map(status).unwrap_or("就绪").to_owned()
        };
        footer = footer.child(div().child(format!(
            "{label}   {done} 完成 · {} 失败 · {} 剩余",
            failed.len(),
            n - done - failed.len()
        )));
        let mut track = div().flex_1();
        if let Some(p) = t.fraction() {
            track = track.child(bar(p, cx));
            footer = footer.child(format!("{:.0}%", p * 100.))
        }
        footer = footer.child(track);
        if t.busy() {
            footer = footer.child(button("cancel", "取消", false, cx, |a, _, _| {
                a.tab().cancel()
            }))
        } else if n > 0 {
            if !failed.is_empty() && tool.map() {
                footer = footer.child(button(
                    "retry",
                    "重试失败项",
                    false,
                    cx,
                    move |a, _, _| a.active().launch(Action::Retry(failed.clone())),
                ))
            }
            let action = match tool {
                Tool::Vzip => format!("压缩 {n} 个视频"),
                Tool::Vcat => format!("合并 {n} 个片段"),
                Tool::Im2pdf => format!("合成 {n} 页 PDF"),
                Tool::V2webp => format!("转换 {n} 个动图"),
            };
            footer = footer.child(
                button("run", action, true, cx, |a, _, _| {
                    a.active().launch(Action::Run)
                })
                .h(px(38.))
                .px_4(),
            )
        }
        v_flex().flex_1().min_h_0().child(body).child(footer)
    }
}
impl Render for Mill {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = v_flex()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(self.tabs(cx));
        root = root.child(if self.tab().settings.is_none() {
            self.home(cx)
        } else {
            self.workspace(cx)
        });
        let shade = || {
            v_flex()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.42))
                .occlude()
        };
        if let Some(edit) = &self.editing {
            root = root.child(
                shade().child(
                    v_flex()
                        .w(px(400.))
                        .gap_4()
                        .p_5()
                        .rounded_xl()
                        .bg(cx.theme().background)
                        .child(edit.title.clone())
                        .child(Input::new(&edit.input))
                        .child(
                            h_flex()
                                .gap_2()
                                .justify_end()
                                .child(button("back", "取消", false, cx, |a, w, cx| {
                                    a.editing = None;
                                    a.focus.focus(w, cx)
                                }))
                                .child(button("apply", "确定", true, cx, Self::apply)),
                        ),
                ),
            );
        }
        if let Some(image) = &self.preview {
            root = root.child(
                shade()
                    .child(
                        img(image.clone())
                            .size(px(460.))
                            .object_fit(gpui_kit::ObjectFit::Contain),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|a, _, _, cx| {
                            a.preview = None;
                            cx.notify()
                        }),
                    ),
            )
        }
        root
    }
}
