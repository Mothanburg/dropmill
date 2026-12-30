use crate::{app::Mill, ui::icon};
use dropmill_core::Skip;
use dropmill_i18n::{t, tr};
use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogEntrance,
    h_flex, v_flex,
};
use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::collections::BTreeMap;

impl Mill {
    fn confirm(
        title: String,
        body: String,
        safe: String,
        danger: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Mill, &mut Context<Mill>) + 'static,
    ) {
        let weak = cx.weak_entity();
        let action = std::rc::Rc::new(action);
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            let action = action.clone();
            dialog
                .entrance(DialogEntrance::None)
                .centered()
                .title(title.clone())
                .description(body.clone())
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("safe")
                                .label(safe.clone())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("danger")
                                .label(danger.clone())
                                .danger()
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = weak.update(cx, |app, cx| {
                                        action(app, cx);
                                        cx.notify();
                                    });
                                }),
                        ),
                )
        });
    }

    pub fn request_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quitting || window.has_active_dialog(cx) {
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
        let body = t!("dialog.quit_body", pending = pending, running = running);
        Self::confirm(
            tr("dialog.quit_title"),
            body,
            tr("dialog.go_back"),
            tr("dialog.quit"),
            window,
            cx,
            Self::exit,
        );
        false
    }

    pub fn close_tab(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let close = move |app: &mut Mill, _: &mut Context<Mill>| {
            if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id) {
                tab.cancel();
                tab.closing = true;
            }
            app.cleanup();
        };
        if tab.running() {
            Self::confirm(
                tr("dialog.stop_title"),
                tr("dialog.stop_body"),
                tr("dialog.keep_running"),
                tr("dialog.stop_and_close"),
                window,
                cx,
                close,
            );
        } else if tab.dirty() {
            Self::confirm(
                tr("dialog.discard_title"),
                tr("dialog.discard_body"),
                tr("dialog.keep_editing"),
                tr("dialog.discard"),
                window,
                cx,
                close,
            );
        } else {
            close(self, cx);
        }
    }

    pub fn import_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(tab) = self.tabs.iter_mut().find(|t| !t.notices.is_empty()) else {
            return;
        };
        let (added, skipped) = tab.notices.pop_front().unwrap();
        let skipped_count = skipped.len();
        let mut summary = t!(
            "dialog.skipped_summary",
            added = added,
            skipped = skipped_count
        );
        if added == 0 {
            summary += &format!(
                "\n{}  {}",
                tr("dialog.supported_formats"),
                tab.tool().unwrap().0.input_spec.extensions.join(", ")
            );
        }
        let mut groups: BTreeMap<String, usize> = BTreeMap::new();
        let mut details = String::new();
        for notice in skipped {
            let label = tr(match notice.code {
                Skip::Unsupported => "skip.unsupported",
                Skip::Duplicate => "skip.duplicate",
                Skip::Empty => "skip.empty",
                Skip::Link => "skip.link",
                Skip::Io => "skip.io",
            });
            *groups.entry(label.clone()).or_insert(0) += 1;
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
            summary += &format!("\n{label}    {count}");
        }
        self.dialog(tr("dialog.skipped_title"), summary, details, window, cx);
    }

    pub fn details(&self, details: String, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog(
            tr("dialog.details_title"),
            String::new(),
            details,
            window,
            cx,
        );
    }

    fn dialog(
        &self,
        title: String,
        summary: String,
        details: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expanded = std::rc::Rc::new(std::cell::Cell::new(summary.is_empty()));
        let more = tr("dialog.file_details");
        let copy = tr("dialog.copy");
        let ok = tr("dialog.ok");
        let wake = self.wake.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (wake, expanded, details) = (wake.clone(), expanded.clone(), details.clone());
            let show = expanded.get();
            let mut body = v_flex().gap_2();
            if !summary.is_empty() {
                body = body.child(summary.clone()).child(
                    Button::new("expand")
                        .ghost()
                        .label(more.clone())
                        .icon(icon(if show {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        }))
                        .on_click(move |_, window, _| {
                            expanded.set(!show);
                            window.refresh();
                        }),
                );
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
                );
            }
            dialog
                .entrance(DialogEntrance::None)
                .centered()
                .title(title.clone())
                .child(body)
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("copy")
                                .label(copy.clone())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        details.clone(),
                                    ));
                                }),
                        )
                        .child(
                            Button::new("ok")
                                .primary()
                                .label(ok.clone())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
                .on_close(move |_, _, _| {
                    let _ = wake.try_send(());
                })
        });
    }
}
