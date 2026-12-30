use crate::{
    app::Mill,
    state::Action,
    theme::{accent, surface},
};
use dropmill_i18n::tr;
use gpui_kit::component::{
    ActiveTheme as _, button::Button, h_flex, resizable::resize_handle, v_flex,
};
use gpui_kit::{
    AppContext as _, Axis, Context, Div, DragMoveEvent, Empty, ExternalPaths,
    InteractiveElement as _, MouseButton, ParentElement as _, Styled as _, TestSupportExt as _,
    Window, div, px,
};

#[derive(Clone, Copy)]
struct ResizeInspector;

impl Mill {
    pub fn render_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let viewport_w = f32::from(window.viewport_size().width);
        let narrow = viewport_w < 940.;
        let show = self.is_inspector_open(window);
        let panel_w = self.width.min(viewport_w - 485.).max(300.);
        let list_w = viewport_w - if show && !narrow { panel_w + 5. } else { 0. };
        let tint = accent(cx);

        let mut left = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_3()
            .gap_2()
            .child(self.render_toolbar(list_w, show, cx));

        if self.tab().tool().unwrap().0.input_spec.ffmpeg
            && self.diagnostic.as_ref().is_some_and(Result::is_err)
        {
            left = left.child(
                Button::new("deps")
                    .label(tr("footer.ffmpeg_unavailable"))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.settings_open = true;
                        cx.notify();
                    })),
            );
        }
        left = left.child(self.render_file_table(list_w - 26., cx));

        let mut body = h_flex()
            .id("workspace-body")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_drag_move::<ResizeInspector>(cx.listener(
                |app, event: &DragMoveEvent<ResizeInspector>, window, cx| {
                    let vw = f32::from(window.viewport_size().width);
                    app.width = (vw - f32::from(event.event.position.x)).clamp(300., 480.);
                    cx.notify();
                },
            ))
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(tint.opacity(0.05)))
            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                app.focus.focus(window, cx);
                app.active().launch(Action::Import(paths.0.to_vec()));
                cx.notify();
            }))
            .child(left);

        if show {
            let panel = div()
                .flex_none()
                .w(px(panel_w))
                .h_full()
                .bg(surface(cx))
                .child(self.render_inspector(window, cx));
            if narrow {
                body = body
                    .child(
                        div()
                            .id("drawer-backdrop")
                            .test_support()
                            .absolute()
                            .inset_0()
                            .bg(gpui_kit::black().opacity(0.28))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _, _, cx| {
                                    app.active().inspector.drawer = false;
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        panel
                            .absolute()
                            .right_0()
                            .top_0()
                            .occlude()
                            .border_l_1()
                            .border_color(cx.theme().border)
                            .shadow_lg(),
                    );
            } else {
                let handle = resize_handle::<ResizeInspector, Empty>("resize", Axis::Horizontal)
                    .on_drag(ResizeInspector, |_, _, _, cx| cx.new(|_| Empty))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, event: &gpui_kit::MouseDownEvent, _, cx| {
                            if event.click_count == 2 {
                                app.width = 320.;
                                cx.notify();
                            }
                        }),
                    );
                body = body.child(handle).child(panel);
            }
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(body)
            .child(self.render_footer(cx))
    }
}
