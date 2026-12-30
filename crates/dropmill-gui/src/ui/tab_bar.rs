use crate::{
    app::Mill,
    ui::{icon, icon_button},
};
use dropmill_core::Status;
use dropmill_i18n::tr;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tab::{Tab as TaskTab, TabBar},
};
use gpui_kit::{
    Context, Div, InteractiveElement as _, MouseButton, ParentElement as _, Styled as _, div, px,
};
use std::collections::HashMap;

impl Mill {
    pub fn render_tab_bar(&self, cx: &mut Context<Self>) -> Div {
        let weak = cx.weak_entity();
        let mut tabs = TabBar::new("tabs")
            .underline()
            .selected_index(self.current)
            .max_width(px(235.))
            .on_click(cx.listener(|app, index: &usize, window, cx| {
                app.current = *index;
                app.settings_open = false;
                app.focus.focus(window, cx);
                cx.notify();
            }))
            .on_reorder(move |from, to, _, cx| {
                let _ = weak.update(cx, |app, cx| {
                    let current = app.tab().id;
                    let tab = app.tabs.remove(from);
                    let pos = to.min(app.tabs.len());
                    app.tabs.insert(pos, tab);
                    app.current = app.tabs.iter().position(|t| t.id == current).unwrap();
                    cx.notify();
                });
            });

        let mut labels: HashMap<String, usize> = HashMap::new();
        for tab in &self.tabs {
            let id = tab.id;
            let (name, graphic) = tab.tool().map_or_else(
                || (tr("tabs.new_task"), "layout-grid"),
                |tool| (tool.0.title(), tool.0.icon),
            );
            let mut label = name.clone();
            if self
                .tabs
                .iter()
                .filter(|other| other.tool() == tab.tool())
                .count()
                > 1
                && let Some(folder) = tab.inputs.origin.as_ref().and_then(|p| p.file_name())
            {
                label = format!("{name} · {}", folder.to_string_lossy());
            }
            let count = labels.entry(label.clone()).or_insert(0);
            *count += 1;
            if *count > 1 {
                label += &format!(" ({count})");
            }

            let mut suffix = h_flex().gap_1();
            if tab.busy() {
                suffix = suffix.child(
                    tab.fraction()
                        .map_or_else(|| tab.runner.phase.label(), |n| format!("{:.0}%", 100. * n)),
                );
            } else if let Some(status) = tab.report.status {
                suffix = suffix.child(icon(match status {
                    Status::Success => "circle-check",
                    Status::Cancelled => "circle-off",
                    _ => "triangle-alert",
                }));
            }
            suffix = suffix.child(
                icon_button(("close", id), "x", tr("tabs.close_task")).on_click(cx.listener(
                    move |app, _, window, cx| {
                        cx.stop_propagation();
                        app.close_tab(id, window, cx);
                        cx.notify();
                    },
                )),
            );

            tabs = tabs.child(
                TaskTab::new()
                    .prefix(icon(graphic))
                    .label(label.clone())
                    .aria_label(label)
                    .suffix(suffix)
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |app, _, window, cx| {
                            app.close_tab(id, window, cx);
                            cx.notify();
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
                icon_button("new", "plus", tr("tabs.new_task")).on_click(cx.listener(
                    |app, _, window, cx| {
                        app.add_tab();
                        app.focus.focus(window, cx);
                        cx.notify();
                    },
                )),
            )
            .child(
                Button::new("settings")
                    .ghost()
                    .small()
                    .icon(icon("settings"))
                    .label(tr("tabs.settings"))
                    .selected(self.settings_open)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.settings_open = !app.settings_open;
                        cx.notify();
                    })),
            )
    }
}
