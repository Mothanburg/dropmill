use crate::{
    app::{Mill, Picker},
    state::{Action, Filter},
    theme::accent,
    ui::{
        column_heading, filter_label, format_bytes, format_clock, icon, icon_button, menu_item,
        warning_label,
    },
};
use dropmill_core::Phase;
use dropmill_i18n::tr;
use dropmill_tools::{Column, Tool};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, ExternalPaths, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _, px, rgb, uniform_list,
};
use std::ops::Range;

#[derive(Clone)]
struct DragFile(usize, u64, usize);

struct DragBadge(String);

impl Render for DragBadge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(cx.theme().background)
            .border_1()
            .border_color(accent(cx))
            .text_color(accent(cx))
            .shadow_md()
            .child(self.0.clone())
    }
}

fn col_width(column: Column) -> f32 {
    match column {
        Column::Number | Column::Page => 44.,
        Column::Name => 0.,
        Column::Resolution | Column::OutputSize => 104.,
        Column::Source | Column::Target => 140.,
        Column::Status => 144.,
        Column::Fps | Column::Frames => 66.,
        _ => 86.,
    }
}

fn cell(column: Column) -> Div {
    let base = div().px_1().truncate();
    if column == Column::Name {
        base.flex_1().min_w_0()
    } else {
        let sized = base.flex_none().w(px(col_width(column)));
        if matches!(column, Column::Status | Column::Source | Column::Target) {
            sized
        } else {
            sized.text_right()
        }
    }
}

fn visible_columns(tool: Tool, extra: &[Column], available: f32) -> Vec<Column> {
    let mut cols = tool.0.table_spec.to_vec();
    let end = cols.len() - 1;
    cols.splice(end..end, extra.iter().copied());
    while cols.iter().map(|&c| col_width(c)).sum::<f32>() + 204. > available {
        let secondary = |c: &Column| {
            !matches!(
                c,
                Column::Name | Column::Status | Column::Page | Column::Number
            )
        };
        if let Some(pos) = cols
            .iter()
            .rposition(|c| secondary(c) && !extra.contains(c))
            .or_else(|| cols.iter().rposition(secondary))
        {
            cols.remove(pos);
        } else {
            break;
        }
    }
    cols
}

impl Mill {
    fn row_menu(&self, index: usize, mut menu: PopupMenu, cx: &Context<Self>) -> PopupMenu {
        let tab = self.tab();
        let weak = cx.weak_entity();
        let file = &tab.inputs.files[index];
        let id = file.id;
        let path = file.path.clone();
        menu = menu.item(menu_item(
            &weak,
            tr("table.menu_reveal_source"),
            move |_, _, cx| cx.reveal_path(&path),
        ));
        if tab.tool().unwrap().0.input_spec.preview {
            let path = file.path.clone();
            menu = menu.item(menu_item(
                &weak,
                tr("table.menu_preview"),
                move |app, _, cx| app.show_preview(path.clone(), cx),
            ));
        }
        let detail = self.row_tooltip(index);
        menu = menu.item(menu_item(
            &weak,
            tr("table.menu_details"),
            move |app, window, cx| app.details(detail.clone(), window, cx),
        ));
        if let Some(path) = tab.report.rows[index]
            .result
            .as_ref()
            .and_then(|r| r.output.clone())
        {
            let open_path = path.clone();
            menu = menu
                .item(menu_item(
                    &weak,
                    tr("table.menu_open_result"),
                    move |_, _, _| {
                        let _ = open::that_detached(&open_path);
                    },
                ))
                .item(menu_item(
                    &weak,
                    tr("table.menu_reveal_output"),
                    move |_, _, cx| cx.reveal_path(&path),
                ));
        }
        if matches!(tab.state(index), Filter::Failed | Filter::Cancelled) {
            menu = menu.item(
                menu_item(&weak, tr("table.menu_retry"), move |app, _, _| {
                    let tab = app.active();
                    if tab.report.status.is_none() {
                        tab.launch(Action::Update);
                    } else if tab.tool().unwrap().map() {
                        tab.launch(Action::Retry(vec![index]));
                    } else {
                        tab.launch(Action::RetryBatch);
                    }
                })
                .disabled(tab.busy()),
            );
        }
        menu.separator().item(
            menu_item(&weak, tr("table.menu_remove"), move |app, _, _| {
                app.active().remove(Some(id));
            })
            .disabled(tab.busy()),
        )
    }

    pub fn row_tooltip(&self, index: usize) -> String {
        let tab = self.tab();
        let file = &tab.inputs.files[index];
        let mut lines = vec![file.path.display().to_string()];

        let mut source_meta = vec![format_bytes(file.bytes)];
        let source = tab.sources.get(index);
        if let Some(src) = source
            && let Some(meta) = &src.info
        {
            let mut spec = format!("{}×{}", meta.width, meta.height);
            if !meta.codec.is_empty() {
                spec.push_str(&format!("  {}", meta.codec));
            }
            source_meta.push(spec);
            if let Some(fps) = meta.fps {
                source_meta.push(format!("{fps:.2} fps"));
            }
            if let Some(secs) = meta.seconds {
                source_meta.push(format_clock(secs));
            }
        }
        lines.push(format!(
            "{}: {}",
            tr("table.tooltip_source"),
            source_meta.join(" · ")
        ));

        if let Some(err) = source.and_then(|s| s.error.as_deref()) {
            lines.push(format!("{}: {err}", tr("table.tooltip_error")));
        }

        if let Some(result) = &tab.report.rows[index].result {
            if let Some(path) = &result.output {
                lines.push(format!(
                    "{}: {} ({})",
                    tr("table.tooltip_result"),
                    path.display(),
                    format_bytes(result.bytes)
                ));
            }
            if !result.message.is_empty() {
                lines.push(result.message.clone());
            }
        } else if source.is_none_or(|s| s.error.is_none())
            && let Some(plan) = &tab.plan
            && let Some(item) = plan.items.get(index)
        {
            if item.width > 0 && item.height > 0 {
                lines.push(format!(
                    "{}: {}×{} → {}",
                    tr("table.tooltip_output"),
                    item.width,
                    item.height,
                    item.output.display()
                ));
            }
            if let Some(code) = &item.warning {
                lines.push(format!(
                    "{}: {}",
                    tr("table.tooltip_warning"),
                    warning_label(code)
                ));
            }
        }

        lines.join("\n")
    }

    fn render_row(
        &self,
        pos: usize,
        index: usize,
        cols: &[Column],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab = self.tab();
        let file = &tab.inputs.files[index];
        let id = file.id;
        let tab_id = tab.id;
        let row = &tab.report.rows[index];
        let info = tab.sources.get(index).and_then(|s| s.info.as_ref());
        let planned = tab.plan.as_ref().map(|p| &p.items[index]);
        let state = tab.state(index);
        let name = file.path.file_name().unwrap().to_string_lossy().to_string();
        let tint = accent(cx);
        let muted = cx.theme().muted_foreground;
        let (graphic, color): (_, Hsla) = match state {
            Filter::Success => ("circle-check", tint),
            Filter::Failed => ("circle-x", cx.theme().danger),
            Filter::Active => ("loader-circle", rgb(0x368ee8).into()),
            Filter::Warning => (
                "triangle-alert",
                if cx.theme().is_dark() {
                    rgb(0xeab657)
                } else {
                    rgb(0xa15b04)
                }
                .into(),
            ),
            Filter::Cancelled => ("circle-off", muted),
            _ => ("circle-dashed", muted),
        };
        let mut status = filter_label(state);
        if state == Filter::Pending && tab.sources.get(index).is_some() && !tab.running() {
            status = Phase::Idle.label();
        }
        if state == Filter::Failed
            && let Some(code) = row
                .result
                .as_ref()
                .and_then(|r| r.error_code)
                .or_else(|| tab.sources.get(index)?.error_code)
        {
            status = code.label();
        }
        if state == Filter::Warning {
            status = warning_label(planned.unwrap().warning.as_deref().unwrap());
        }
        if state == Filter::Active {
            status = row.progress.map_or_else(
                || row.phase.label(),
                |v| format!("{:.0}%", (v * 100.).min(99.)),
            );
        }
        if let Some(res) = &row.result
            && res.status == dropmill_core::Status::Success
        {
            status = format_bytes(res.bytes);
        }

        let group_name = SharedString::from(format!("row-{id}"));
        let menu_open = self.open_row_menu == Some(id);
        let mut el = h_flex()
            .id(("row", id as usize))
            .test_support()
            .aria_label(format!("{name}   {status}"))
            .group(group_name.clone())
            .h(px(38.))
            .w_full()
            .px_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(tab.table.selected.contains(&id), |e| {
                e.bg(tint.opacity(0.13))
            })
            .hover(move |s| s.bg(tint.opacity(0.08)));

        for &col in cols {
            if col == Column::Name {
                let stem = file
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone());
                let ext = file
                    .path
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();
                el = el.child(
                    div().flex_1().min_w_0().px_1().child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .child(div().flex_shrink(1.).min_w_0().truncate().child(stem))
                            .when(!ext.is_empty(), |r| r.child(div().flex_none().child(ext))),
                    ),
                );
            } else if col == Column::Status {
                el = el.child(
                    cell(col).child(
                        h_flex()
                            .pl_2()
                            .gap_1()
                            .text_color(color)
                            .text_size(px(12.))
                            .child(icon(graphic))
                            .child(div().truncate().child(status.clone())),
                    ),
                );
            } else {
                let text = match col {
                    Column::Number | Column::Page => Some((index + 1).to_string()),
                    Column::Resolution => info.map(|m| format!("{}×{}", m.width, m.height)),
                    Column::Bytes => Some(format_bytes(file.bytes)),
                    Column::OutputSize => planned
                        .filter(|p| p.width > 0)
                        .map(|p| format!("{}×{}", p.width, p.height)),
                    Column::Fps => planned.and_then(|p| p.fps).map(|n| format!("{n:.2}")),
                    Column::Frames => {
                        info.and_then(|m| Some(format!("{:.0}", m.seconds? * planned?.fps?)))
                    }
                    Column::Duration => info.and_then(|m| m.seconds.map(format_clock)),
                    Column::Codec => info.map(|m| m.codec.clone()),
                    Column::Source => file.path.parent().map(|p| p.display().to_string()),
                    Column::Target => row
                        .result
                        .as_ref()
                        .and_then(|r| r.output.as_ref())
                        .or_else(|| planned.map(|p| &p.output))
                        .map(|p| p.display().to_string()),
                    _ => None,
                };
                el = el.child(
                    cell(col)
                        .text_size(px(12.))
                        .text_color(muted)
                        .when(!matches!(col, Column::Source | Column::Target), |d| {
                            d.font_family(cx.theme().mono_font_family.clone())
                        })
                        .child(text.unwrap_or_else(|| "—".into())),
                );
            }
        }

        let weak = cx.weak_entity();
        let menu = move |m: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            if let Some(app) = weak.upgrade() {
                app.update(cx, |app, cx| {
                    if app.tab().id == tab_id
                        && app
                            .tab()
                            .inputs
                            .files
                            .get(index)
                            .is_some_and(|f| f.id == id)
                    {
                        app.row_menu(index, m, cx)
                    } else {
                        m
                    }
                })
            } else {
                m
            }
        };
        let tip = self.row_tooltip(index);
        let weak_open = cx.weak_entity();
        let actions_button = icon_button(("item", id as usize), "ellipsis", tr("table.actions"))
            .dropdown_menu(menu.clone())
            .on_open_change(move |open, _, cx| {
                let _ = weak_open.update(cx, |app, cx| {
                    if *open {
                        app.open_row_menu = Some(id);
                    } else if app.open_row_menu == Some(id) {
                        app.open_row_menu = None;
                    }
                    cx.notify();
                });
            });

        el = el
            .child(
                div()
                    .w(px(32.))
                    .flex_none()
                    .when(!menu_open, |d| {
                        d.invisible().group_hover(group_name, |d| d.visible())
                    })
                    .child(actions_button),
            )
            .when(!menu_open, |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |app, event: &ClickEvent, window, cx| {
                app.focus.focus(window, cx);
                let mods = event.modifiers();
                app.active()
                    .select(pos, mods.shift, mods.control || mods.platform);
                if event.click_count() == 2 && app.tab().tool().unwrap().0.input_spec.preview {
                    app.show_preview(app.tab().inputs.files[index].path.clone(), cx);
                }
                cx.notify();
            }));

        if !tab.busy() && tab.table.filter == Filter::All {
            el = el
                .on_drag(DragFile(tab_id, id, index), move |_, _, _, cx| {
                    cx.new(|_| DragBadge(name.clone()))
                })
                .drag_over::<DragFile>(move |s, drag, _, _| {
                    if drag.2 < index {
                        s.border_b_2().border_color(tint)
                    } else {
                        s.border_t_2().border_color(tint)
                    }
                })
                .on_drop(cx.listener(move |app, drag: &DragFile, _, cx| {
                    if drag.0 == app.tab().id {
                        app.active().reorder(drag.1, id);
                        cx.notify();
                    }
                }));
        }

        el.context_menu(menu).into_any_element()
    }

    pub fn render_file_table(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.tab();
        let id = tab.id;
        let tool = tab.tool().unwrap();
        let tint = accent(cx);
        let mut list = v_flex()
            .id("drop")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .overflow_hidden()
            .drag_over::<ExternalPaths>(move |s, _, _, _| {
                s.border_color(tint).bg(tint.opacity(0.08))
            })
            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                app.focus.focus(window, cx);
                app.active().launch(Action::Import(paths.0.to_vec()));
                cx.notify();
            }));

        if tab.inputs.files.is_empty() {
            let exts = tool.0.input_spec.extensions;
            list = list
                .items_center()
                .justify_center()
                .gap_3()
                .child(icon("files").size(px(40.)).text_color(tint))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(tr("table.drop_title")),
                )
                .child(
                    Button::new("pick")
                        .label(tr("toolbar.add_files"))
                        .icon(icon("plus"))
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.pick(Picker::Files, window, cx);
                        })),
                )
                .child(
                    Button::new("extensions")
                        .ghost()
                        .small()
                        .label(format!(
                            "{} …",
                            exts[..exts.len().min(5)].join("   ").to_uppercase()
                        ))
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.details(exts.join("   "), window, cx);
                        })),
                );
        } else {
            let cols = visible_columns(tool, &tab.table.extra, width);
            let mut header = h_flex()
                .id("file-header")
                .test_support()
                .w_full()
                .px_2()
                .h(px(36.))
                .flex_none()
                .bg(cx.theme().muted)
                .text_color(cx.theme().muted_foreground)
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM);
            for &col in &cols {
                header = header.child(
                    cell(col)
                        .when(col == Column::Status, |d| d.pl_3())
                        .child(column_heading(col)),
                );
            }
            list = list.child(header.child(div().flex_none().w(px(32.))));
            if tab.table.visible.is_empty() {
                list = list.child(
                    div()
                        .p_6()
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("table.no_matching_files")),
                );
            } else {
                list = list.child(
                    uniform_list(
                        ("files", id),
                        tab.table.visible.len(),
                        cx.processor(move |app, range: Range<usize>, _, cx| {
                            range
                                .filter_map(|pos| {
                                    app.tab()
                                        .table
                                        .visible
                                        .get(pos)
                                        .map(|&idx| app.render_row(pos, idx, &cols, cx))
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&tab.table.scroll)
                    .size_full(),
                );
            }
        }
        list.into_any_element()
    }
}
