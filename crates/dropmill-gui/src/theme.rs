use crate::settings::{Appearance, Preferences};
use gpui_kit::component::{
    ActiveTheme as _,
    theme::{Theme, ThemeMode},
};
use gpui_kit::{App, Hsla, Window, px, rgb};

pub fn accent(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        rgb(0x2db8a5).into()
    } else {
        rgb(0x087f72).into()
    }
}

pub fn surface(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        rgb(0x161a20).into()
    } else {
        rgb(0xf4f6f8).into()
    }
}

pub fn apply_theme(preferences: &Preferences, window: &mut Window, cx: &mut App) {
    let locale = dropmill_i18n::set_language(preferences.language);
    gpui_kit::component::set_locale(locale);
    match preferences.appearance {
        Appearance::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        Appearance::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        Appearance::System => Theme::sync_system_appearance(Some(window), cx),
    }
    let dark = cx.theme().is_dark();
    let (primary, hover, active, fg): (Hsla, Hsla, Hsla, Hsla) = if dark {
        (
            rgb(0x2db8a5).into(),
            rgb(0x3ccbb7).into(),
            rgb(0x249e8d).into(),
            rgb(0x071917).into(),
        )
    } else {
        (
            rgb(0x087f72).into(),
            rgb(0x066a5f).into(),
            rgb(0x055950).into(),
            gpui_kit::white(),
        )
    };
    Theme::update(cx, |theme| {
        theme.colors.primary = primary;
        theme.colors.primary_hover = hover;
        theme.colors.primary_active = active;
        theme.colors.primary_foreground = fg;
        theme.colors.button_primary = primary;
        theme.colors.button_primary_hover = hover;
        theme.colors.button_primary_active = active;
        theme.colors.button_primary_foreground = fg;
        theme.colors.slider_bar = primary;
        theme.colors.ring = primary.opacity(0.45);
        theme.radius = px(6.);
    });
}
