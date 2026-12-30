use crate::{
    app::{Mill, Picker},
    settings::Appearance,
    theme::apply_theme,
};
use dropmill_i18n::{Language, tr};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, button::Button, h_flex, v_flex,
};
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

impl Mill {
    pub fn render_settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut page = v_flex().gap_4().p_6().max_w(px(740.)).w_full().child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("settings.title")),
                )
                .child(
                    Button::new("return")
                        .label(tr("settings.done"))
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.settings_open = false;
                            app.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
        );

        let mut lang_row = h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(150.)).child(tr("settings.language")));
        for (idx, (lang, label)) in [
            (Language::System, tr("settings.system")),
            (Language::ZhCn, "简体中文".to_owned()),
            (Language::En, "English".to_owned()),
        ]
        .into_iter()
        .enumerate()
        {
            lang_row = lang_row.child(
                Button::new(("pref-lang", idx))
                    .label(label)
                    .selected(self.preferences.language == lang)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.preferences.language = lang;
                        apply_theme(&app.preferences, window, cx);
                        for tab in &mut app.tabs {
                            tab.inspector.refresh_language();
                        }
                        app.save_preferences();
                        cx.notify();
                    })),
            );
        }
        page = page.child(lang_row);

        let mut theme_row = h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(150.)).child(tr("settings.appearance")));
        for (idx, (appearance, label)) in [
            (Appearance::System, tr("settings.system")),
            (Appearance::Light, tr("settings.light")),
            (Appearance::Dark, tr("settings.dark")),
        ]
        .into_iter()
        .enumerate()
        {
            theme_row = theme_row.child(
                Button::new(("pref-theme", idx))
                    .label(label)
                    .selected(self.preferences.appearance == appearance)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.preferences.appearance = appearance;
                        apply_theme(&app.preferences, window, cx);
                        app.save_preferences();
                        cx.notify();
                    })),
            );
        }
        page = page.child(theme_row);

        let dir = self
            .preferences
            .directory
            .as_ref()
            .map_or_else(|| "PATH".to_owned(), |p| p.display().to_string());
        page = page
            .child(
                div()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .pt_4()
                    .child(tr("settings.ffmpeg_dir")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().truncate().child(dir))
                    .child(Button::new("browse").label(tr("settings.browse")).on_click(
                        cx.listener(|app, _, window, cx| {
                            app.pick(Picker::Ffmpeg, window, cx);
                        }),
                    ))
                    .child(
                        Button::new("path")
                            .label(tr("settings.use_path"))
                            .on_click(cx.listener(|app, _, _, cx| app.media_dir(None, cx))),
                    )
                    .child(
                        Button::new("check")
                            .label(if self.checking {
                                tr("settings.checking")
                            } else {
                                tr("settings.check")
                            })
                            .disabled(self.checking)
                            .on_click(cx.listener(|app, _, _, cx| app.check_media(cx))),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        self.diagnostic
                            .clone()
                            .map(|r| r.unwrap_or_else(|e| e))
                            .unwrap_or_default(),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(self.config_error.clone()),
            )
            .child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(concat!(
                        "DropMill  ",
                        env!("CARGO_PKG_VERSION"),
                        "  ·  GPL-3.0-or-later"
                    )),
            );

        v_flex()
            .id("settings-scroll")
            .flex_1()
            .w_full()
            .min_h_0()
            .items_center()
            .overflow_y_scroll()
            .child(page)
            .into_any_element()
    }
}
