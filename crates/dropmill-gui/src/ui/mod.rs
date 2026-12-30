pub mod dialogs;
pub mod file_table;
pub mod footer;
pub mod home;
pub mod inspector;
pub mod settings;
pub mod tab_bar;
pub mod toolbar;
pub mod workspace;

use crate::{app::Mill, state::Filter};
use dropmill_i18n::tr;
use dropmill_tools::Column;
use gpui_kit::component::{
    Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::PopupMenuItem,
};
use gpui_kit::{Context, ElementId, SharedString, Styled as _, WeakEntity, Window, px};

pub fn format_bytes(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.2} GB", n as f64 / 1_073_741_824.)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / 1_048_576.)
    } else {
        format!("{:.1} KB", n as f64 / 1024.)
    }
}

pub fn format_clock(seconds: f64) -> String {
    let total = seconds as u64;
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        total / 60 % 60,
        total % 60
    )
}

pub fn icon(name: &str) -> Icon {
    Icon::default()
        .path(format!("icons/{name}.svg"))
        .size(px(16.))
}

pub fn icon_button(id: impl Into<ElementId>, name: &str, title: impl Into<SharedString>) -> Button {
    let title: SharedString = title.into();
    Button::new(id)
        .small()
        .ghost()
        .icon(icon(name))
        .accessibility_label(title.clone())
        .tooltip(title)
}

pub fn menu_item(
    weak: &WeakEntity<Mill>,
    label: impl Into<SharedString>,
    action: impl Fn(&mut Mill, &mut Window, &mut Context<Mill>) + 'static,
) -> PopupMenuItem {
    let weak = weak.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = weak.update(cx, |app, cx| {
            action(app, window, cx);
            cx.notify();
        });
    })
}

pub fn filter_label(filter: Filter) -> String {
    tr(match filter {
        Filter::All => "filter.all",
        Filter::Pending => "filter.pending",
        Filter::Active => "filter.active",
        Filter::Success => "filter.success",
        Filter::Warning => "filter.warning",
        Filter::Failed => "filter.failed",
        Filter::Cancelled => "filter.cancelled",
    })
}

pub fn warning_label(code: &str) -> String {
    tr(match code {
        "padding" => "warning.padding",
        "silence" => "warning.silence",
        "large_animation" => "warning.large_animation",
        "hdr" => "warning.hdr",
        _ => "warning.generic",
    })
}

pub fn column_heading(column: Column) -> String {
    tr(match column {
        Column::Number => "table.col_number",
        Column::Page => "table.col_page",
        Column::Name => "table.col_name",
        Column::Resolution => "table.col_resolution",
        Column::OutputSize => "table.col_output_size",
        Column::Bytes => "table.col_bytes",
        Column::Duration => "table.col_duration",
        Column::Fps => "table.col_fps",
        Column::Status => "table.col_status",
        Column::Source => "table.col_source",
        Column::Target => "table.col_target",
        Column::Codec => "table.col_codec",
        Column::Frames => "table.col_frames",
    })
}
