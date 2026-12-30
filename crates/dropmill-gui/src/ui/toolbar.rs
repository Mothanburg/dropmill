use crate::{
    app::{Mill, Picker},
    state::{Action, Filter},
    ui::{column_heading, filter_label, icon, icon_button, menu_item},
};
use dropmill_core::Sort;
use dropmill_i18n::tr;
use dropmill_tools::Column;
use gpui_kit::component::{
    Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _, DropdownButton},
    h_flex,
    menu::DropdownMenu as _,
};
use gpui_kit::{
    Context, Div, ParentElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

impl Mill {
    pub fn render_toolbar(&self, width: f32, inspector_open: bool, cx: &mut Context<Self>) -> Div {
        let tab = self.tab();
        let filter = tab.table.filter;
        let locked = tab.busy();
        let running = tab.running();
        let recursive = tab.recursive;
        let compact = width < 575.;

        let weak = cx.weak_entity();
        let add_split = DropdownButton::new("add-split")
            .small()
            .disabled(running)
            .menu_accessibility_label(tr("toolbar.import_options"))
            .button(
                Button::new("add")
                    .icon(icon("plus"))
                    .label(tr("toolbar.add_files"))
                    .disabled(running)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.pick(Picker::Files, window, cx);
                    })),
            )
            .dropdown_menu(move |menu, _, _| {
                menu.item(menu_item(&weak, tr("toolbar.add_folder"), |app, w, cx| {
                    app.pick(Picker::Folders, w, cx);
                }))
                .item(
                    menu_item(&weak, tr("toolbar.include_subfolders"), move |app, _, _| {
                        app.active().recursive = !recursive;
                    })
                    .checked(recursive),
                )
            });

        let weak = cx.weak_entity();
        let sort_label = tr("toolbar.sort");
        let sort_tip = if filter != Filter::All {
            tr("toolbar.sort_disabled_filtered")
        } else {
            sort_label.clone()
        };
        let sort = Button::new("sort")
            .small()
            .ghost()
            .icon(icon("arrow-down-wide-narrow"))
            .when(!compact, |b| b.label(sort_label.clone()))
            .accessibility_label(sort_label)
            .tooltip(sort_tip)
            .disabled(locked || filter != Filter::All)
            .dropdown_menu(move |mut menu, _, _| {
                for (key, sort_mode) in [
                    ("toolbar.sort_name", Some(Sort::Name)),
                    ("toolbar.sort_path", Some(Sort::Path)),
                    ("toolbar.sort_modified", Some(Sort::Modified)),
                    ("toolbar.sort_reverse", None),
                    ("toolbar.sort_listed", Some(Sort::Listed)),
                ] {
                    menu = menu.item(menu_item(&weak, tr(key), move |app, _, _| {
                        let tab = app.active();
                        if tab.busy() || tab.table.filter != Filter::All {
                            return;
                        }
                        if let Some(mode) = sort_mode {
                            tab.inputs.sort(mode);
                        } else {
                            tab.inputs.files.reverse();
                        }
                        tab.launch(Action::Update);
                    }));
                }
                menu
            });

        let weak = cx.weak_entity();
        let filter_btn_label = if filter == Filter::All {
            tr("toolbar.filter")
        } else {
            filter_label(filter)
        };
        let filters = Button::new("filter")
            .small()
            .ghost()
            .icon(icon("list-filter"))
            .selected(filter != Filter::All)
            .accessibility_label(tr("toolbar.filter"))
            .tooltip(filter_btn_label.clone())
            .when(!compact, |b| b.label(filter_btn_label))
            .dropdown_menu(move |mut menu, _, _| {
                for f in [
                    Filter::All,
                    Filter::Pending,
                    Filter::Active,
                    Filter::Success,
                    Filter::Warning,
                    Filter::Failed,
                    Filter::Cancelled,
                ] {
                    menu = menu.item(
                        menu_item(&weak, filter_label(f), move |app, _, _| {
                            app.active().filter(f);
                        })
                        .checked(f == filter),
                    );
                }
                menu
            });

        let weak = cx.weak_entity();
        let extra = tab.table.extra.clone();
        let optional = tab.tool().unwrap().0.optional;
        let selected = !tab.table.selected.is_empty();
        let more = icon_button("more", "ellipsis", tr("toolbar.more")).dropdown_menu(
            move |mut menu, _, _| {
                menu = menu
                    .item(
                        menu_item(&weak, tr("toolbar.remove_selection"), |app, _, _| {
                            app.active().remove(None);
                        })
                        .disabled(locked || !selected),
                    )
                    .item(
                        menu_item(&weak, tr("toolbar.clear_list"), |app, _, _| {
                            app.active().select_all();
                            app.active().remove(None);
                        })
                        .disabled(locked || filter != Filter::All),
                    )
                    .item(menu_item(
                        &weak,
                        tr("toolbar.toggle_inspector"),
                        |app, window, _| app.toggle_panel(window),
                    ))
                    .separator()
                    .label(tr("toolbar.optional_columns"));
                for &col in [Column::Source, Column::Target].iter().chain(optional) {
                    menu = menu.item(
                        menu_item(&weak, column_heading(col), move |app, _, _| {
                            let extra = &mut app.active().table.extra;
                            if extra.contains(&col) {
                                extra.retain(|c| *c != col);
                            } else {
                                extra.push(col);
                            }
                        })
                        .checked(extra.contains(&col)),
                    );
                }
                menu
            },
        );

        let mut bar = h_flex()
            .flex_none()
            .h(px(34.))
            .gap_1()
            .child(add_split)
            .child(sort)
            .child(filters)
            .child(div().flex_1())
            .child(more);

        if !inspector_open {
            bar = bar.child(
                icon_button("toggle", "panel-right", tr("toolbar.show_inspector")).on_click(
                    cx.listener(|app, _, window, cx| {
                        app.toggle_panel(window);
                        cx.notify();
                    }),
                ),
            );
        }

        bar
    }
}
