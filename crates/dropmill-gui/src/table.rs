use super::*;
use Column::*;
use Column::{Duration, Status};
use gpui_kit::{Hsla, WeakEntity, rgb};
use std::ops::Range;
use view::{accent, bytes, clock, icon, small_icon};
#[derive(Clone)]
struct DragFile(usize, u64, usize);
struct Drag(String);
impl Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_2()
            .rounded_md()
            .bg(cx.theme().background)
            .text_color(accent(cx))
            .child(self.0.clone())
    }
}
fn menu_item(
    weak: &WeakEntity<Mill>,
    label: &'static str,
    f: impl Fn(&mut Mill, &mut Window, &mut Context<Mill>) + 'static,
) -> PopupMenuItem {
    let weak = weak.clone();
    PopupMenuItem::new(label).on_click(move |_, w, cx| {
        let _ = weak.update(cx, |a, cx| {
            f(a, w, cx);
            cx.notify()
        });
    })
}
fn heading(c: Column, zh: bool) -> &'static str {
    match c {
        Number => Label("#", "#"),
        Page => Label("页", "Page"),
        Name => Label("文件名", "File name"),
        Resolution => Label("分辨率", "Resolution"),
        OutputSize => Label("输出尺寸", "Output"),
        Bytes => Label("大小", "Size"),
        Duration => Label("时长", "Duration"),
        Fps => Label("帧率", "FPS"),
        Status => Label("状态", "Status"),
        Source => Label("来源目录", "Folder"),
        Target => Label("输出路径", "Target"),
        Codec => Label("编码", "Codec"),
        Frames => Label("帧数", "Frames"),
    }
    .get(zh)
}
fn width(c: Column) -> f32 {
    match c {
        Number | Page => 44.,
        Name => 0.,
        Resolution | OutputSize => 104.,
        Source | Target => 140.,
        Status => 120.,
        Fps | Frames => 66.,
        _ => 86.,
    }
}
fn cell(c: Column) -> Div {
    let d = div().px_1().truncate();
    if c == Name {
        d.flex_1().min_w_0()
    } else {
        let d = d.flex_none().w(px(width(c)));
        if matches!(c, Status | Source | Target) {
            d
        } else {
            d.text_right()
        }
    }
}
fn label(f: Filter, zh: bool) -> &'static str {
    match f {
        Filter::All => Label("全部", "All"),
        Filter::Pending => Label("等待", "Pending"),
        Filter::Active => Label("处理中", "Active"),
        Filter::Success => Label("成功", "Done"),
        Filter::Warning => Label("警告", "Warning"),
        Filter::Failed => Label("失败", "Failed"),
        Filter::Cancelled => Label("已取消", "Cancelled"),
    }
    .get(zh)
}
fn warning(code: &str, zh: bool) -> &'static str {
    match code {
        "padding" => Label("补边", "Padding"),
        "silence" => Label("填充静音", "Silence"),
        "large_animation" => Label("动图可能较大", "Large WebP"),
        "hdr" => Label("HDR 未映射", "HDR unmapped"),
        _ => Label("警告", "Warning"),
    }
    .get(zh)
}
fn columns(tool: Tool, extra: &[Column], available: f32) -> Vec<Column> {
    let mut cols = tool.0.table_spec.to_vec();
    let end = cols.len() - 1;
    cols.splice(end..end, extra.iter().copied());
    while cols.iter().map(|&c| width(c)).sum::<f32>() + 204. > available {
        let secondary = |c: &Column| !matches!(c, Name | Status | Page | Number);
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
    pub fn toolbar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let zh = self.zh();
        let t = self.tab();
        let filter = t.table.filter;
        let lock = t.busy();
        let run = t.running();
        let recursive = t.recursive;
        let weak = cx.weak_entity();
        let compact = width < 575.;
        let add = Button::new("add")
            .small()
            .icon(icon("plus"))
            .label(self.tr("添加文件", "Add files"))
            .disabled(run)
            .on_click(cx.listener(|a, _, w, cx| a.pick(Picker::Files, w, cx)));
        let folders = small_icon("folders", "chevron-down", self.tr("添加目录", "Add folder"))
            .disabled(run)
            .dropdown_menu(move |m, _, _| {
                m.item(menu_item(
                    &weak,
                    Label("添加目录", "Add folder").get(zh),
                    |a, w, cx| a.pick(Picker::Folders, w, cx),
                ))
                .item(
                    menu_item(
                        &weak,
                        Label("递归导入子目录", "Include subfolders").get(zh),
                        move |a, _, _| a.active().recursive = !recursive,
                    )
                    .checked(recursive),
                )
            });
        let weak = cx.weak_entity();
        let sort = Button::new("sort")
            .small()
            .ghost()
            .icon(icon("arrow-down-wide-narrow"))
            .when(!compact, |b| b.label(self.tr("排序", "Sort")))
            .accessibility_label(self.tr("排序", "Sort"))
            .disabled(lock || filter != Filter::All)
            .dropdown_menu(move |mut m, _, _| {
                for (title, sort) in [
                    (Label("文件名", "File name"), Some(Sort::Name)),
                    (Label("来源路径", "Source path"), Some(Sort::Path)),
                    (Label("修改时间", "Modified"), Some(Sort::Modified)),
                    (Label("反转顺序", "Reverse"), None),
                    (Label("恢复导入顺序", "Import order"), Some(Sort::Listed)),
                ] {
                    m = m.item(menu_item(&weak, title.get(zh), move |a, _, _| {
                        let t = a.active();
                        if t.busy() || t.table.filter != Filter::All {
                            return;
                        }
                        if let Some(sort) = sort {
                            t.inputs.sort(sort)
                        } else {
                            t.inputs.files.reverse()
                        }
                        t.launch(Action::Update)
                    }))
                }
                m
            });
        let weak = cx.weak_entity();
        let filters = Button::new("filter")
            .small()
            .ghost()
            .icon(icon("list-filter"))
            .selected(filter != Filter::All)
            .accessibility_label(self.tr("筛选", "Filter"))
            .when(!compact, |b| {
                b.label(if filter == Filter::All {
                    self.tr("筛选", "Filter")
                } else {
                    label(filter, zh)
                })
            })
            .dropdown_menu(move |mut m, _, _| {
                for f in [
                    Filter::All,
                    Filter::Pending,
                    Filter::Active,
                    Filter::Success,
                    Filter::Warning,
                    Filter::Failed,
                    Filter::Cancelled,
                ] {
                    m = m.item(
                        menu_item(&weak, label(f, zh), move |a, _, _| a.active().filter(f))
                            .checked(f == filter),
                    )
                }
                m
            });
        let weak = cx.weak_entity();
        let extra = t.table.extra.clone();
        let optional = t.tool().unwrap().0.optional;
        let selected = !t.table.selected.is_empty();
        let more = small_icon("more", "ellipsis", self.tr("更多", "More")).dropdown_menu(
            move |mut m, _, _| {
                m = m
                    .item(
                        menu_item(
                            &weak,
                            Label("移除选中项", "Remove selection").get(zh),
                            |a, _, _| a.active().remove(None),
                        )
                        .disabled(lock || !selected),
                    )
                    .item(
                        menu_item(
                            &weak,
                            Label("清空列表", "Clear list").get(zh),
                            |a, _, _| {
                                a.active().select_all();
                                a.active().remove(None)
                            },
                        )
                        .disabled(lock || filter != Filter::All),
                    )
                    .item(menu_item(
                        &weak,
                        Label("切换属性栏", "Toggle inspector").get(zh),
                        |a, w, _| a.toggle_panel(w),
                    ))
                    .separator()
                    .label(Label("附加列", "Optional columns").get(zh));
                for &c in [Source, Target].iter().chain(optional) {
                    m = m.item(
                        menu_item(&weak, heading(c, zh), move |a, _, _| {
                            let extra = &mut a.active().table.extra;
                            if extra.contains(&c) {
                                extra.retain(|col| *col != c)
                            } else {
                                extra.push(c)
                            }
                        })
                        .checked(extra.contains(&c)),
                    )
                }
                m
            },
        );
        h_flex()
            .flex_none()
            .h(px(34.))
            .gap_1()
            .child(h_flex().child(add).child(folders))
            .child(sort)
            .child(filters)
            .child(div().flex_1())
            .child(more)
            .child(
                small_icon(
                    "toggle",
                    "panel-right",
                    self.tr("输出设置", "Output settings"),
                )
                .on_click(cx.listener(|a, _, w, cx| {
                    a.toggle_panel(w);
                    cx.notify()
                })),
            )
    }
    fn toggle_panel(&mut self, w: &Window) {
        let ui = &mut self.active().inspector;
        if w.viewport_size().width < px(940.) {
            ui.drawer = !ui.drawer
        } else {
            ui.collapsed = !ui.collapsed
        }
    }
    fn row_menu(&self, i: usize, mut menu: PopupMenu, cx: &Context<Self>) -> PopupMenu {
        let t = self.tab();
        let weak = cx.weak_entity();
        let f = &t.inputs.files[i];
        let id = f.id;
        let path = f.path.clone();
        menu = menu.item(menu_item(
            &weak,
            self.tr("定位来源", "Reveal source"),
            move |_, _, cx| cx.reveal_path(&path),
        ));
        if t.tool().unwrap().0.input_spec.preview {
            let path = f.path.clone();
            menu = menu.item(menu_item(
                &weak,
                self.tr("预览", "Preview"),
                move |a, _, cx| a.show(path.clone(), cx),
            ))
        }
        let detail = self.tooltip(i);
        menu = menu.item(menu_item(
            &weak,
            self.tr("详情", "Details"),
            move |a, w, cx| a.details(detail.clone(), w, cx),
        ));
        if let Some(path) = t.report.rows[i]
            .result
            .as_ref()
            .and_then(|r| r.output.clone())
        {
            let p = path.clone();
            menu = menu
                .item(menu_item(
                    &weak,
                    self.tr("打开结果", "Open result"),
                    move |_, _, _| {
                        let _ = open::that_detached(&p);
                    },
                ))
                .item(menu_item(
                    &weak,
                    self.tr("定位结果", "Reveal output"),
                    move |_, _, cx| cx.reveal_path(&path),
                ))
        }
        if matches!(t.state(i), Filter::Failed | Filter::Cancelled) {
            menu = menu.item(
                menu_item(&weak, self.tr("重试", "Retry"), move |a, _, _| {
                    let t = a.active();
                    if t.report.status.is_none() {
                        t.launch(Action::Update)
                    } else if t.tool().unwrap().map() {
                        t.launch(Action::Retry(vec![i]))
                    } else {
                        t.launch(Action::RetryBatch)
                    }
                })
                .disabled(t.busy()),
            )
        }
        menu.separator().item(
            menu_item(&weak, self.tr("移除", "Remove"), move |a, _, _| {
                a.active().remove(Some(id))
            })
            .disabled(t.busy()),
        )
    }
    fn tooltip(&self, i: usize) -> String {
        let t = self.tab();
        let f = &t.inputs.files[i];
        let mut text = format!("{}\n{}", f.path.display(), bytes(f.bytes));
        if let Some(s) = t.sources.get(i) {
            if let Some(m) = &s.info {
                text += &format!("    {}×{}  {}", m.width, m.height, m.codec);
                if let Some(fps) = m.fps {
                    text += &format!("  {fps:.2} fps")
                }
                if let Some(s) = m.seconds {
                    text += &format!("  {}", clock(s))
                }
            }
            if let Some(e) = &s.error {
                text += &format!("\n{e}")
            }
        }
        if let Some(r) = &t.report.rows[i].result {
            if let Some(p) = &r.output {
                text += &format!("\n{}   {}", p.display(), bytes(r.bytes))
            }
            text += &format!("\n{}", r.message);
        } else if let Some(p) = &t.plan {
            let item = &p.items[i];
            text += &format!(
                "\n{}×{}    {}",
                item.width,
                item.height,
                item.output.display()
            );
            if let Some(code) = &item.warning {
                text += &format!("\n{}", warning(code, self.zh()))
            }
        }
        text
    }
    fn row(&self, pos: usize, i: usize, cols: &[Column], cx: &mut Context<Self>) -> AnyElement {
        let t = self.tab();
        let zh = self.zh();
        let f = &t.inputs.files[i];
        let id = f.id;
        let tid = t.id;
        let row = &t.report.rows[i];
        let info = t.sources.get(i).and_then(|s| s.info.as_ref());
        let planned = t.plan.as_ref().map(|p| &p.items[i]);
        let state = t.state(i);
        let name = f.path.file_name().unwrap().to_string_lossy().to_string();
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
        let mut status = label(state, zh).to_string();
        if state == Filter::Pending && t.sources.get(i).is_some() && !t.running() {
            status = Phase::Idle.label(zh).into()
        }
        if state == Filter::Failed
            && let Some(code) = row
                .result
                .as_ref()
                .and_then(|r| r.error_code)
                .or_else(|| t.sources.get(i)?.error_code)
        {
            status = code.label(zh).into()
        }
        if state == Filter::Warning {
            status = warning(planned.unwrap().warning.as_deref().unwrap(), zh).into()
        }
        if state == Filter::Active {
            status = row.progress.map_or_else(
                || row.phase.label(zh).to_owned(),
                |v| format!("{:.0}%", (v * 100.).min(99.)),
            )
        }
        if let Some(r) = &row.result
            && r.status == dropmill_core::Status::Success
        {
            status = bytes(r.bytes)
        }
        let mut el = h_flex()
            .id(("row", id as usize))
            .test_support()
            .aria_label(format!("{name}   {status}"))
            .group("row")
            .h(px(38.))
            .w_full()
            .px_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(t.table.selected.contains(&id), |e| e.bg(tint.opacity(0.13)))
            .hover(move |s| s.bg(tint.opacity(0.08)));
        for &c in cols {
            if c == Name {
                el =
                    el.child(
                        cell(c).child(
                            h_flex()
                                .child(div().min_w_0().truncate().child(
                                    f.path.file_stem().unwrap().to_string_lossy().to_string(),
                                ))
                                .child(div().flex_none().child(format!(
                                    ".{}",
                                    f.path.extension().unwrap_or_default().to_string_lossy()
                                ))),
                        ),
                    );
            } else if c == Status {
                el = el.child(
                    cell(c).child(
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
                let text = match c {
                    Number | Page => Some((i + 1).to_string()),
                    Resolution => info.map(|m| format!("{}×{}", m.width, m.height)),
                    Bytes => Some(bytes(f.bytes)),
                    OutputSize => planned
                        .filter(|p| p.width > 0)
                        .map(|p| format!("{}×{}", p.width, p.height)),
                    Fps => planned.and_then(|p| p.fps).map(|n| format!("{n:.2}")),
                    Frames => info.and_then(|m| Some(format!("{:.0}", m.seconds? * planned?.fps?))),
                    Duration => info.and_then(|m| m.seconds.map(clock)),
                    Codec => info.map(|m| m.codec.clone()),
                    Source => f.path.parent().map(|p| p.display().to_string()),
                    Target => row
                        .result
                        .as_ref()
                        .and_then(|r| r.output.as_ref())
                        .or_else(|| planned.map(|p| &p.output))
                        .map(|p| p.display().to_string()),
                    _ => None,
                };
                el = el.child(
                    cell(c)
                        .text_size(px(12.))
                        .text_color(muted)
                        .when(!matches!(c, Source | Target), |d| {
                            d.font_family(cx.theme().mono_font_family.clone())
                        })
                        .child(text.unwrap_or_else(|| "—".into())),
                )
            }
        }
        let weak = cx.weak_entity();
        let menu = move |m: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            if let Some(a) = weak.upgrade() {
                a.update(cx, |a, cx| {
                    if a.tab().id == tid && a.tab().inputs.files.get(i).is_some_and(|f| f.id == id)
                    {
                        a.row_menu(i, m, cx)
                    } else {
                        m
                    }
                })
            } else {
                m
            }
        };
        let tip = self.tooltip(i);
        el = el
            .child(
                div()
                    .w(px(32.))
                    .flex_none()
                    .invisible()
                    .group_hover("row", |d| d.visible())
                    .child(
                        small_icon(("item", i), "ellipsis", self.tr("操作", "Actions"))
                            .dropdown_menu(menu.clone()),
                    ),
            )
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |a, e: &ClickEvent, w, cx| {
                a.focus.focus(w, cx);
                let m = e.modifiers();
                a.active().select(pos, m.shift, m.control || m.platform);
                if e.click_count() == 2 && a.tab().tool().unwrap().0.input_spec.preview {
                    a.show(a.tab().inputs.files[i].path.clone(), cx)
                }
                cx.notify()
            }));
        if !t.busy() && t.table.filter == Filter::All {
            el = el
                .on_drag(DragFile(tid, id, i), move |_, _, _, cx| {
                    cx.new(|_| Drag(name.clone()))
                })
                .drag_over::<DragFile>(move |s, drag, _, _| {
                    if drag.2 < i {
                        s.border_b_2().border_color(tint)
                    } else {
                        s.border_t_2().border_color(tint)
                    }
                })
                .on_drop(cx.listener(move |a, d: &DragFile, _, cx| {
                    if d.0 == a.tab().id {
                        a.active().reorder(d.1, id);
                        cx.notify()
                    }
                }))
        }
        el.context_menu(menu).into_any_element()
    }
    pub fn table(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.tab();
        let id = t.id;
        let tool = t.tool().unwrap();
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
                s.border_color(tint).bg(tint.opacity(0.1))
            })
            .on_drop(cx.listener(|a, paths: &ExternalPaths, w, cx| {
                a.focus.focus(w, cx);
                a.active().launch(Action::Import(paths.0.to_vec()));
                cx.notify()
            }));
        if t.inputs.files.is_empty() {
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
                        .child(self.tr("拖入文件或目录", "Drop files or folders here")),
                )
                .child(
                    Button::new("pick")
                        .label(self.tr("添加文件", "Add files"))
                        .icon(icon("plus"))
                        .on_click(cx.listener(|a, _, w, cx| a.pick(Picker::Files, w, cx))),
                )
                .child(
                    Button::new("extensions")
                        .ghost()
                        .small()
                        .label(format!(
                            "{} …",
                            exts[..exts.len().min(5)].join("   ").to_uppercase()
                        ))
                        .on_click(
                            cx.listener(move |a, _, w, cx| a.details(exts.join("   "), w, cx)),
                        ),
                )
        } else {
            let cols = columns(tool, &t.table.extra, width);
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
            for &c in &cols {
                header = header.child(
                    cell(c)
                        .when(c == Status, |d| d.pl_3())
                        .child(heading(c, self.zh())),
                )
            }
            list = list.child(header.child(div().flex_none().w(px(32.))));
            if t.table.visible.is_empty() {
                list = list.child(
                    div()
                        .p_6()
                        .text_center()
                        .child(self.tr("无匹配的文件", "No matching files")),
                )
            } else {
                list = list.child(
                    uniform_list(
                        ("files", id),
                        t.table.visible.len(),
                        cx.processor(move |a, range: Range<usize>, _, cx| {
                            range
                                .filter_map(|pos| {
                                    a.tab()
                                        .table
                                        .visible
                                        .get(pos)
                                        .map(|&i| a.row(pos, i, &cols, cx))
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&t.table.scroll)
                    .size_full(),
                )
            }
        }
        list.into_any_element()
    }
}
