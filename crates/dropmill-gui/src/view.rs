use super::*;
use gpui_kit::{Hsla, rgb};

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
pub fn bytes(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.2} GB", n as f64 / 1073741824.)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / 1048576.)
    } else {
        format!("{:.1} KB", n as f64 / 1024.)
    }
}
pub fn clock(s: f64) -> String {
    let t = s as u64;
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}
use gpui_kit::component::{
    progress::Progress,
    tab::{Tab as TaskTab, TabBar},
};
pub fn icon(name: &str) -> Icon {
    Icon::default()
        .path(format!("icons/{name}.svg"))
        .size(px(16.))
}
pub fn small_icon(id: impl Into<gpui_kit::ElementId>, name: &str, title: &'static str) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon(name))
        .accessibility_label(title)
        .tooltip(title)
}
impl Mill {
    fn tabs_view(&self, cx: &mut Context<Self>) -> Div {
        let weak = cx.weak_entity();
        let mut tabs = TabBar::new("tabs")
            .underline()
            .selected_index(self.current)
            .max_width(px(235.))
            .on_click(cx.listener(|a, index: &usize, w, cx| {
                a.current = *index;
                a.settings_open = false;
                a.focus.focus(w, cx);
                cx.notify()
            }))
            .on_reorder(move |from, to, _, cx| {
                let _ = weak.update(cx, |a, cx| {
                    let current = a.tab().id;
                    let t = a.tabs.remove(from);
                    let pos = to.min(a.tabs.len());
                    a.tabs.insert(pos, t);
                    a.current = a.tabs.iter().position(|t| t.id == current).unwrap();
                    cx.notify()
                });
            });
        let mut labels = HashMap::new();
        for t in &self.tabs {
            let id = t.id;
            let (name, graphic) = t
                .tool()
                .map_or((self.tr("新任务", "New task"), "layout-grid"), |tool| {
                    (tool.0.title.get(self.zh()), tool.0.icon)
                });
            let mut label = name.to_owned();
            if self
                .tabs
                .iter()
                .filter(|other| other.tool() == t.tool())
                .count()
                > 1
                && let Some(folder) = t.inputs.origin.as_ref().and_then(|p| p.file_name())
            {
                label = format!("{} · {}", name, folder.to_string_lossy());
            }
            let count = labels.entry(label.clone()).or_insert(0);
            *count += 1;
            if *count > 1 {
                label += &format!(" ({count})")
            }
            let mut suffix = h_flex().gap_1();
            if t.busy() {
                suffix = suffix.child(t.fraction().map_or_else(
                    || t.runner.phase.label(self.zh()).to_owned(),
                    |n| format!("{:.0}%", 100. * n),
                ))
            } else if let Some(status) = t.report.status {
                suffix = suffix.child(icon(match status {
                    Status::Success => "circle-check",
                    Status::Cancelled => "circle-off",
                    _ => "triangle-alert",
                }))
            }
            suffix = suffix.child(
                small_icon(("close", id), "x", self.tr("关闭任务", "Close task")).on_click(
                    cx.listener(move |a, _, w, cx| {
                        cx.stop_propagation();
                        a.close(id, w, cx);
                        cx.notify()
                    }),
                ),
            );
            tabs = tabs.child(
                TaskTab::new()
                    .prefix(icon(graphic))
                    .label(label.clone())
                    .aria_label(label)
                    .suffix(suffix)
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |a, _, w, cx| {
                            a.close(id, w, cx);
                            cx.notify()
                        }),
                    ),
            );
        }
        h_flex()
            .w_full()
            .flex_none()
            .h(px(46.))
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().min_w_0().child(tabs))
            .child(
                small_icon("new", "plus", self.tr("新建任务", "New task")).on_click(cx.listener(
                    |a, _, w, cx| {
                        a.add();
                        a.focus.focus(w, cx);
                        cx.notify()
                    },
                )),
            )
            .child(
                Button::new("settings")
                    .ghost()
                    .small()
                    .icon(icon("settings"))
                    .label(self.tr("设置", "Settings"))
                    .selected(self.settings_open)
                    .on_click(cx.listener(|a, _, _, cx| {
                        a.settings_open = !a.settings_open;
                        cx.notify()
                    })),
            )
    }
    fn home(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tint = accent(cx);
        let muted = cx.theme().muted_foreground;
        let search = self.tr("搜索工具", "Search tools");
        let input = self.text_input("search", self.tab().query.clone(), search, w, cx);
        let mut body = v_flex().max_w(px(820.)).w_full().p_6().gap_5().child(
            h_flex()
                .gap_3()
                .child(icon("layers").size(px(26.)).text_color(tint))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(20.))
                        .child("DropMill"),
                )
                .child(div().flex_1())
                .child(
                    div().w(px(225.)).child(
                        Input::new(&input)
                            .small()
                            .prefix(icon("search"))
                            .cleanable(true)
                            .aria_label(search),
                    ),
                ),
        );
        let matches = self.matching();
        if matches.is_empty() {
            body = body.child(self.tr("没有匹配的工具", "No tools found"))
        }
        for model in [ExecutionModel::Map, ExecutionModel::Reduce] {
            let tools = matches
                .iter()
                .enumerate()
                .filter(|(_, t)| t.0.model == model)
                .collect::<Vec<_>>();
            if tools.is_empty() {
                continue;
            }
            let mut group = v_flex().gap_2().child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(if model == ExecutionModel::Map {
                        self.tr("逐个处理", "Individual files")
                    } else {
                        self.tr("合成处理", "Combine files")
                    }),
            );
            for pair in tools.chunks(2) {
                let mut row = h_flex().gap_3().w_full();
                for &(i, &tool) in pair {
                    let active = self.tab().highlight == i;
                    let d = tool.descriptor();
                    row = row.child(
                        h_flex()
                            .id(d.id)
                            .test_support()
                            .aria_label(d.title.get(self.zh()))
                            .focusable()
                            .focus_visible(move |s| s.border_2().border_color(tint))
                            .flex_1()
                            .h(px(98.))
                            .p_4()
                            .gap_3()
                            .bg(cx.theme().background)
                            .rounded_lg()
                            .border_1()
                            .border_color(if active { tint } else { cx.theme().border })
                            .cursor_pointer()
                            .hover(move |s| s.border_color(tint).bg(tint.opacity(0.06)))
                            .child(
                                h_flex()
                                    .size(px(44.))
                                    .justify_center()
                                    .bg(tint.opacity(0.1))
                                    .rounded_lg()
                                    .child(icon(d.icon).size(px(23.)).text_color(tint)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(15.))
                                            .child(d.title.get(self.zh())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(muted)
                                            .child(d.description.get(self.zh())),
                                    ),
                            )
                            .child(icon("chevron-right").text_color(muted))
                            .on_click(cx.listener(move |a, _, w, cx| {
                                a.choose(tool, cx);
                                a.focus.focus(w, cx);
                                cx.notify()
                            })),
                    )
                }
                if pair.len() == 1 {
                    row = row.child(div().flex_1())
                }
                group = group.child(row)
            }
            body = body.child(group)
        }
        v_flex()
            .id("catalog")
            .flex_1()
            .w_full()
            .items_center()
            .bg(bg(cx))
            .pt(px(if w.viewport_size().height > px(620.) {
                76.
            } else {
                0.
            }))
            .overflow_y_scroll()
            .child(body)
            .into_any_element()
    }
    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let t = self.tab();
        let r = &t.report;
        let tool = t.tool().unwrap();
        let n = t.inputs.files.len();
        let zh = self.zh();
        let mut row = h_flex()
            .flex_none()
            .w_full()
            .h(px(64.))
            .border_t_1()
            .border_color(cx.theme().border)
            .px_4()
            .gap_3();
        let info = if t.busy() && t.runner.phase == Phase::Scanning {
            Phase::Scanning.label(zh).into()
        } else if t.busy() {
            format!(
                "{}    {} / {}    {}s",
                t.runner.phase.label(zh),
                if t.runner.phase == Phase::Probing {
                    r.read
                } else {
                    r.progress as usize
                },
                n,
                t.elapsed()
            )
        } else if n == 0 {
            self.tr("等待添加文件", "Waiting for files").into()
        } else if let Some(out) = &r.artifact
            && let Some(p) = &out.output
        {
            format!(
                "{}    {}    {}s",
                p.file_name().unwrap().to_string_lossy(),
                bytes(out.bytes),
                t.elapsed()
            )
        } else if r.status == Some(Status::Cancelled) {
            self.tr("已取消", "Cancelled").into()
        } else if tool.map() && r.status.is_some() {
            format!(
                "{} {}    {} {}    {}{}",
                r.ok,
                self.tr("成功", "done"),
                r.failed,
                self.tr("失败", "failed"),
                if r.delta > 0 {
                    "+"
                } else if r.delta < 0 {
                    "−"
                } else {
                    ""
                },
                bytes(r.delta.unsigned_abs() as u64)
            )
        } else {
            let mut text = format!("{n} {}    {}", self.tr("个文件", "files"), bytes(r.bytes));
            if r.duration > 0. {
                text += &format!("    {}", clock(r.duration))
            }
            text
        };
        let mut summary = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(div().truncate().child(info));
        if t.busy() {
            let p = t.fraction();
            summary = summary.child(
                Progress::new("progress")
                    .loading(p.is_none())
                    .value((p.unwrap_or(0.) * 100.) as f32)
                    .color(accent(cx)),
            )
        }
        row = row.child(summary);
        if t.busy() {
            return row.child(
                Button::new("cancel")
                    .label(self.tr("取消任务", "Cancel"))
                    .on_click(cx.listener(|a, _, _, _| a.tab().cancel())),
            );
        }
        if !r.message.is_empty() {
            let msg = r.message.clone();
            row = row.child(
                Button::new("details")
                    .small()
                    .label(self.tr("查看错误", "Error details"))
                    .on_click(cx.listener(move |a, _, w, cx| a.details(msg.clone(), w, cx))),
            )
        }
        if r.failed + r.warnings > 0 && !(tool.map() && r.status.is_some()) {
            let (count, filter, label) = if r.failed > 0 {
                (r.failed, Filter::Failed, self.tr("失败", "failed"))
            } else {
                (r.warnings, Filter::Warning, self.tr("警告", "warnings"))
            };
            row = row.child(
                Button::new("problems")
                    .small()
                    .ghost()
                    .icon(icon("triangle-alert"))
                    .label(format!("{count} {label}"))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        a.active().filter(filter);
                        cx.notify()
                    })),
            )
        }
        if let Some(path) = r.artifact.as_ref().and_then(|r| r.output.clone()) {
            let p = path.clone();
            return row
                .child(
                    Button::new("locate")
                        .label(self.tr("定位文件", "Reveal"))
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
                .child(
                    Button::new("open")
                        .primary()
                        .label(self.tr("打开结果", "Open result"))
                        .on_click(move |_, _, _| {
                            let _ = open::that_detached(&p);
                        }),
                );
        }
        if tool.map() && r.status.is_some() {
            if r.ok > 0 {
                row = row.child(
                    Button::new("results")
                        .label(self.tr("查看结果", "Results"))
                        .on_click(cx.listener(|a, _, _, cx| {
                            a.active().filter(Filter::Success);
                            cx.notify()
                        })),
                )
            }
            if r.failed > 0 {
                return row.child(
                    Button::new("retry")
                        .primary()
                        .label(self.tr("重试失败项", "Retry failed"))
                        .disabled(!t.inspector.valid())
                        .on_click(cx.listener(|a, _, _, cx| {
                            let ids = (0..a.tab().report.rows.len())
                                .filter(|&i| a.tab().state(i) == Filter::Failed)
                                .collect();
                            a.active().launch(Action::Retry(ids));
                            cx.notify()
                        })),
                );
            }
            if r.status == Some(Status::Success) {
                return row;
            }
        }
        row.child(
            Button::new("run")
                .primary()
                .icon(icon("play"))
                .label(tool.0.action.get(zh))
                .disabled(!t.can_run())
                .on_click(cx.listener(|a, _, _, cx| {
                    a.active().launch(Action::Run);
                    cx.notify()
                })),
        )
    }
    fn workspace(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(w.viewport_size().width);
        let narrow = width < 940.;
        let show = if narrow {
            self.tab().inspector.drawer
        } else {
            !self.tab().inspector.collapsed
        };
        let pw = self.width.min(width - 485.).max(300.);
        let list_w = width - if show { pw + 5. } else { 0. };
        let mut left = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_3()
            .gap_2()
            .child(self.toolbar(list_w, cx));
        if self.tab().tool().unwrap().0.input_spec.ffmpeg
            && self.diagnostic.as_ref().is_some_and(Result::is_err)
        {
            left = left.child(
                Button::new("deps")
                    .label(self.tr(
                        "未找到 FFmpeg，打开设置",
                        "FFmpeg unavailable · Open settings",
                    ))
                    .on_click(cx.listener(|a, _, _, cx| {
                        a.settings_open = true;
                        cx.notify()
                    })),
            )
        }
        left = left.child(self.table(list_w - 26., cx));
        let mut body = h_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .when(narrow && show, |row| row.pr(px(pw)))
            .child(left);
        if show {
            let panel = div()
                .flex_none()
                .w(px(pw))
                .h_full()
                .bg(bg(cx))
                .child(self.panel(w, cx));
            if narrow {
                body = body.child(
                    panel
                        .absolute()
                        .right_0()
                        .top_0()
                        .occlude()
                        .border_l_1()
                        .border_color(cx.theme().border)
                        .shadow_lg(),
                )
            } else {
                let tint = accent(cx);
                body = body
                    .child(
                        div()
                            .id("resize")
                            .h_full()
                            .w(px(5.))
                            .border_l_1()
                            .border_color(cx.theme().border)
                            .cursor_col_resize()
                            .hover(move |s| s.bg(tint))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|a, _, _, _| a.resizing = true),
                            ),
                    )
                    .child(panel)
            }
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(body)
            .child(self.footer(cx))
    }
}
impl Render for Mill {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = v_flex()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|a, e: &gpui_kit::MouseMoveEvent, w, cx| {
                if a.resizing {
                    a.resizing = e.pressed_button == Some(MouseButton::Left);
                    a.width = f32::from(w.viewport_size().width - e.position.x).clamp(300., 480.);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|a, _, _, _| a.resizing = false),
            )
            .child(self.tabs_view(cx));
        if self.settings_open {
            root = root.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .child(self.settings_page(cx)),
            )
        } else if self.tab().tool().is_none() {
            root = root.child(self.home(w, cx))
        } else {
            root = root.child(self.workspace(w, cx))
        }
        if let Some(image) = &self.preview {
            root = root.child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .bg(gpui_kit::black().opacity(0.56))
                    .occlude()
                    .child(
                        img(image.clone())
                            .size(px(450.))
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
