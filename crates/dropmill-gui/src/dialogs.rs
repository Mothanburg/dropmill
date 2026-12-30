use super::*;
use dropmill_core::Skip;
use std::collections::BTreeMap;
impl Mill {
    fn confirm(
        title: &'static str,
        body: String,
        safe: &'static str,
        danger: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Mill, &mut Context<Mill>) + 'static,
    ) {
        let weak = cx.weak_entity();
        let action = std::rc::Rc::new(action);
        w.open_alert_dialog(cx, move |d, _, _| {
            let weak = weak.clone();
            let action = action.clone();
            d.entrance(gpui_kit::component::dialog::DialogEntrance::None)
                .centered()
                .title(title)
                .description(body.clone())
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("safe")
                                .label(safe)
                                .primary()
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(Button::new("danger").label(danger).danger().on_click(
                            move |_, w, cx| {
                                w.close_dialog(cx);
                                let _ = weak.update(cx, |a, cx| {
                                    action(a, cx);
                                    cx.notify()
                                });
                            },
                        )),
                )
        });
    }
    pub fn request_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quitting || w.has_active_dialog(cx) {
            return false;
        }
        let running = self.tabs.iter().filter(|t| t.running()).count();
        let pending = self
            .tabs
            .iter()
            .filter(|t| !t.running() && t.dirty())
            .count();
        if pending + running == 0 {
            cx.quit();
            return true;
        }
        let body = if self.zh() {
            format!("未完成任务 {pending} 个，运行中 {running} 个。已写入的文件将保留。")
        } else {
            format!("{pending} unfinished, {running} running. Completed files will be kept.")
        };
        Self::confirm(
            self.tr("退出 DropMill？", "Quit DropMill?"),
            body,
            self.tr("返回", "Go back"),
            self.tr("退出", "Quit"),
            w,
            cx,
            Self::exit,
        );
        false
    }
    pub fn close(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let close = move |a: &mut Mill, _: &mut Context<Mill>| {
            if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) {
                t.cancel();
                t.closing = true;
            }
            a.cleanup()
        };
        if tab.running() {
            Self::confirm(
                self.tr("停止任务并关闭？", "Stop and close?"),
                self.tr("已完成的输出将保留。", "Completed files will be kept.")
                    .into(),
                self.tr("继续运行", "Keep running"),
                self.tr("停止并关闭", "Stop and close"),
                w,
                cx,
                close,
            )
        } else if tab.dirty() {
            Self::confirm(
                self.tr("放弃此任务？", "Discard this task?"),
                self.tr(
                    "将丢弃输入列表和设置。",
                    "The input list and settings will be lost.",
                )
                .into(),
                self.tr("继续编辑", "Keep editing"),
                self.tr("放弃任务", "Discard"),
                w,
                cx,
                close,
            )
        } else {
            close(self, cx)
        }
    }
    pub fn import_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if w.has_active_dialog(cx) {
            return;
        }
        let zh = self.zh();
        let Some(t) = self.tabs.iter_mut().find(|t| !t.notices.is_empty()) else {
            return;
        };
        let (added, skipped) = t.notices.pop_front().unwrap();
        let n = skipped.len();
        let mut summary = if zh {
            format!("已添加 {added} 个文件，跳过 {n} 个。")
        } else {
            format!("{added} added, {n} skipped.")
        };
        if added == 0 {
            summary += if zh {
                "\n支持格式  "
            } else {
                "\nSupported formats  "
            };
            summary += &t.tool().unwrap().0.input_spec.extensions.join(", ");
        }
        let mut groups = BTreeMap::new();
        let mut details = String::new();
        for notice in skipped {
            let label = match notice.code {
                Skip::Unsupported => Label("格式不支持", "Unsupported type"),
                Skip::Duplicate => Label("文件已存在", "Already added"),
                Skip::Empty => Label("空目录", "Empty folder"),
                Skip::Link => Label("链接", "Link"),
                Skip::Io => Label("读取失败", "Read error"),
            }
            .get(zh);
            *groups.entry(label).or_insert(0) += 1;
            details += &format!(
                "{}   {}   {}\n",
                notice.path.display(),
                label,
                if notice.code == Skip::Io {
                    &notice.reason
                } else {
                    ""
                }
            );
        }
        for (label, count) in groups {
            summary += &format!("\n{label}    {count}")
        }
        self.dialog(
            self.tr("部分文件未能添加", "Some files were skipped"),
            summary,
            details,
            w,
            cx,
        )
    }
    pub fn details(&self, details: String, w: &mut Window, cx: &mut Context<Self>) {
        self.dialog(self.tr("详情", "Details"), String::new(), details, w, cx)
    }
    fn dialog(
        &self,
        title: &'static str,
        summary: String,
        details: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expanded = std::rc::Rc::new(std::cell::Cell::new(summary.is_empty()));
        let (more, copy, ok) = (
            self.tr("文件详情", "File details"),
            self.tr("复制", "Copy"),
            self.tr("知道了", "OK"),
        );
        let wake = self.wake.clone();
        w.open_dialog(cx, move |d, _, cx| {
            let (wake, expanded, details) = (wake.clone(), expanded.clone(), details.clone());
            let show = expanded.get();
            let mut body = v_flex().gap_2();
            if !summary.is_empty() {
                body = body.child(summary.clone()).child(
                    Button::new("expand")
                        .ghost()
                        .label(more)
                        .icon(view::icon(if show {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        }))
                        .on_click(move |_, w, _| {
                            expanded.set(!show);
                            w.refresh()
                        }),
                )
            }
            if show {
                body = body.child(
                    div()
                        .id("detail")
                        .max_h(px(155.))
                        .w_full()
                        .overflow_y_scroll()
                        .text_xs()
                        .bg(cx.theme().muted)
                        .p_2()
                        .child(details.clone()),
                )
            }
            d.entrance(gpui_kit::component::dialog::DialogEntrance::None)
                .centered()
                .title(title)
                .child(body)
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("copy").label(copy).on_click(move |_, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                details.clone(),
                            ))
                        }))
                        .child(
                            Button::new("ok")
                                .primary()
                                .label(ok)
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        ),
                )
                .on_close(move |_, _, _| {
                    let _ = wake.try_send(());
                })
        });
    }
}
