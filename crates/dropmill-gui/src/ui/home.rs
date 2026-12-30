use crate::{
    app::Mill,
    theme::{accent, surface},
    ui::icon,
};
use dropmill_core::ExecutionModel;
use dropmill_i18n::{t, tr};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, input::Input, v_flex};
use gpui_kit::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, px,
};

impl Mill {
    pub fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tint = accent(cx);
        let muted = cx.theme().muted_foreground;
        let search_label = tr("home.search_tools");
        let input = self.ensure_text_input(
            "search",
            self.tab().query.clone(),
            search_label.clone(),
            window,
            cx,
        );
        let mut body = v_flex().max_w(px(820.)).w_full().p_6().gap_5().child(
            h_flex()
                .gap_3()
                .child(icon("layers").size(px(26.)).text_color(tint))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(20.))
                        .child(tr("app.name")),
                )
                .child(div().flex_1())
                .child(
                    div().w(px(225.)).child(
                        Input::new(&input)
                            .small()
                            .prefix(icon("search"))
                            .cleanable(true)
                            .aria_label(search_label),
                    ),
                ),
        );

        if !self.home_dropped_videos.is_empty() {
            body = body.child(
                h_flex()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(tint.opacity(0.1))
                    .border_1()
                    .border_color(tint.opacity(0.4))
                    .text_color(tint)
                    .gap_2()
                    .child(icon("files"))
                    .child(t!(
                        "home.drop_videos_hint",
                        count = self.home_dropped_videos.len()
                    )),
            );
        }

        let matches = self.matching_tools();
        if matches.is_empty() {
            body = body.child(div().text_color(muted).child(tr("home.no_tools_found")));
        }

        for model in [ExecutionModel::Map, ExecutionModel::Reduce] {
            let tools = matches
                .iter()
                .enumerate()
                .filter(|(_, tool)| tool.0.model == model)
                .collect::<Vec<_>>();
            if tools.is_empty() {
                continue;
            }
            let mut group = v_flex().gap_2().child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(if model == ExecutionModel::Map {
                        tr("home.group_map")
                    } else {
                        tr("home.group_reduce")
                    }),
            );
            for pair in tools.chunks(2) {
                let mut row = h_flex().gap_3().w_full();
                for &(index, &tool) in pair {
                    let active = self.tab().highlight == index;
                    let desc = tool.descriptor();
                    let title = desc.title();
                    let subtitle = desc.description();
                    row = row.child(
                        h_flex()
                            .id(desc.id)
                            .test_support()
                            .aria_label(title.clone())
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
                                    .child(icon(desc.icon).size(px(23.)).text_color(tint)),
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
                                            .child(title),
                                    )
                                    .child(
                                        div().text_size(px(12.)).text_color(muted).child(subtitle),
                                    ),
                            )
                            .child(icon("chevron-right").text_color(muted))
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.choose(tool, cx);
                                app.focus.focus(window, cx);
                                cx.notify();
                            })),
                    );
                }
                if pair.len() == 1 {
                    row = row.child(div().flex_1());
                }
                group = group.child(row);
            }
            body = body.child(group);
        }

        v_flex()
            .id("catalog")
            .flex_1()
            .w_full()
            .items_center()
            .bg(surface(cx))
            .pt(px(if window.viewport_size().height > px(620.) {
                76.
            } else {
                0.
            }))
            .overflow_y_scroll()
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(tint.opacity(0.06)))
            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                app.focus.focus(window, cx);
                app.handle_home_drop(paths.0.to_vec(), cx);
                cx.notify();
            }))
            .child(body)
            .into_any_element()
    }
}
