use crate::{
    app::{Mill, Picker},
    theme::accent,
    ui::{icon, icon_button},
};
use dropmill_i18n::{t, tr};
use dropmill_tools::{EffectiveDisplay, Kind, Parameter, Quality};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction},
    menu::{DropdownMenu as _, PopupMenuItem},
    select::{SearchableVec, Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use std::time::Duration;

fn option_label(key: &str, value: &str) -> String {
    match value {
        "h264" => "H.264 / AVC".into(),
        "h265" => "H.265 / HEVC".into(),
        "mpeg4" => "MPEG-4 Part 2".into(),
        "ts" => "MPEG-TS".into(),
        "mp4" | "mov" | "mkv" | "avi" | "mp3" | "aac" => value.to_uppercase(),
        "auto" => tr("options.auto"),
        "original" => tr("options.original"),
        "none" => tr("options.none"),
        "small" => tr("options.small"),
        "balanced" => tr("options.balanced"),
        "high" => tr("options.high"),
        "portrait" => tr("options.portrait"),
        "landscape" => tr("options.landscape"),
        _ if key == "preset" => match value {
            "ultrafast" => tr("options.preset_ultrafast"),
            "superfast" => tr("options.preset_superfast"),
            "veryfast" => tr("options.preset_veryfast"),
            "faster" => tr("options.preset_faster"),
            "fast" => tr("options.preset_fast"),
            "medium" => tr("options.preset_medium"),
            "slow" => tr("options.preset_slow"),
            "slower" => tr("options.preset_slower"),
            "veryslow" => tr("options.preset_veryslow"),
            "default" => tr("options.webp_default"),
            "picture" => tr("options.webp_picture"),
            "photo" => tr("options.webp_photo"),
            "drawing" => tr("options.webp_drawing"),
            "icon" => tr("options.webp_icon"),
            "text" => tr("options.webp_text"),
            _ => value.to_owned(),
        },
        _ => value.to_owned(),
    }
}

fn format_stepped(kind: Kind, value: f64) -> String {
    match kind {
        Kind::Fps(_) => {
            if (value - value.round()).abs() < 1e-6 {
                format!("{}", value.round() as u32)
            } else {
                format!("{value:.2}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            }
        }
        _ => format!("{}", value.round() as u32),
    }
}

fn step_bounds(kind: Kind) -> Option<(f64, f64, f64, f64)> {
    match kind {
        Kind::Number(lo, hi) => {
            Some((f64::from(lo), f64::from(hi), 1., f64::from(lo.midpoint(hi))))
        }
        Kind::Size => Some((2., 32768., 2., 720.)),
        Kind::Fps(_) => Some((1., 240., 1., 24.)),
        _ => None,
    }
}

impl Mill {
    pub fn ensure_text_input(
        &mut self,
        key: &'static str,
        value: String,
        placeholder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = self.tab().inspector.inputs.get(key).cloned() {
            let focused = input.focus_handle(cx).is_focused(window);
            let pending = self.tab().inspector.pending.contains_key(key);
            let has_error = self.tab().inspector.errors.contains_key(key);
            let dragging = self.tab().inspector.dragging_slider == Some(key);
            let placeholder_changed =
                self.tab().inspector.placeholders.get(key) != Some(&placeholder);
            if !focused
                && !pending
                && !has_error
                && !dragging
                && input.read(cx).value().as_ref() != value.as_str()
            {
                input.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
            }
            if !focused && placeholder_changed {
                input.update(cx, |state, cx| {
                    state.set_placeholder(placeholder.clone(), window, cx);
                });
                self.active()
                    .inspector
                    .placeholders
                    .insert(key, placeholder);
            }
            return input;
        }

        let tab_id = self.tab().id;
        let kind = self
            .tab()
            .settings
            .as_ref()
            .and_then(|s| s.field(key))
            .map(|f| f.kind);

        // Intentionally do NOT set `.min()`/`.max()`/`.step()` on InputState:
        // gpui-base disables the decrement button whenever text is empty and `min` is set.
        // Instead, we handle `NumberInputEvent::Step` below so both `-` and `+` step
        // directly from the current effective/inferred value.
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder.clone())
                .default_value(value)
        });
        self.active()
            .inspector
            .placeholders
            .insert(key, placeholder);

        cx.subscribe(&input, move |app, input, event: &InputEvent, cx| {
            if !matches!(
                event,
                InputEvent::Change | InputEvent::PressEnter { .. } | InputEvent::Blur
            ) {
                return;
            }
            let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id) else {
                return;
            };
            if tab.inspector.inputs.get(key) != Some(&input) || tab.running() {
                return;
            }
            let val = input.read(cx).value().to_string();
            if key == "search" {
                tab.query = val;
                tab.highlight = 0;
                cx.notify();
                return;
            }
            if !matches!(event, InputEvent::Change) {
                if tab.inspector.pending.contains_key(key)
                    || (val.trim().is_empty()
                        && (tab.inspector.errors.contains_key(key)
                            || tab.settings.as_ref().is_some_and(|s| s.is_overridden(key))
                            || (key == "path" && tab.is_custom_output_path())))
                {
                    tab.apply(key, &val);
                }
                cx.notify();
                return;
            }
            tab.inspector.revision += 1;
            let version = tab.inspector.revision;
            tab.inspector.pending.insert(key, version);
            tab.modified = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(260))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id)
                        && tab.inspector.pending.get(key) == Some(&version)
                    {
                        tab.apply(key, &val);
                        cx.notify();
                    }
                });
            })
            .detach();
        })
        .detach();

        if let Some(kind) = kind
            && let Some((lo, hi, step, fallback)) = step_bounds(kind)
        {
            cx.subscribe_in(
                &input,
                window,
                move |app, input, event: &NumberInputEvent, window, cx| {
                    let NumberInputEvent::Step(action) = event;
                    let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id) else {
                        return;
                    };
                    if tab.running() {
                        return;
                    }
                    let current_text = input.read(cx).value().to_string();
                    let base = current_text
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .or_else(|| {
                            tab.settings.as_ref().and_then(|s| {
                                s.effective_display(key, tab.plan.as_deref()).numeric()
                            })
                        })
                        .unwrap_or(fallback);
                    let delta = match action {
                        StepAction::Increment => step,
                        StepAction::Decrement => -step,
                    };
                    let next = (base + delta).clamp(lo, hi);
                    let formatted = format_stepped(kind, next);
                    input.update(cx, |state, cx| {
                        state.set_value(formatted.clone(), window, cx);
                    });
                    tab.apply(key, &formatted);
                    cx.notify();
                },
            )
            .detach();
        }

        self.active().inspector.inputs.insert(key, input.clone());
        input
    }

    fn field_error(&self, key: &str, cx: &App) -> Option<Div> {
        self.tab().inspector.errors.get(key).map(|err| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(err.display())
        })
    }

    fn render_select(
        &mut self,
        param: Parameter,
        value: String,
        mut choices: Vec<String>,
        effective: &EffectiveDisplay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab_id = self.tab().id;
        let key = param.key;
        if !choices.contains(&value) {
            choices.push(value.clone());
        }
        let pairs: Vec<(String, String)> = choices
            .iter()
            .map(|c| {
                let label = if c == "auto"
                    && let EffectiveDisplay::AutoLabeled { text, .. } = effective
                {
                    text.clone()
                } else {
                    option_label(key, c)
                };
                (c.clone(), label)
            })
            .collect();
        let selected_label = pairs
            .iter()
            .find(|(v, _)| v == &value)
            .map(|(_, l)| l.clone());
        let index = pairs
            .iter()
            .position(|(v, _)| v == &value)
            .map(IndexPath::new);

        let state = if let Some((cached, state)) = self.tab().inspector.selects.get(key)
            && *cached == pairs
            && state.read(cx).selected_value() == selected_label.as_ref()
        {
            state.clone()
        } else {
            let labels: Vec<String> = pairs.iter().map(|(_, l)| l.clone()).collect();
            let values: Vec<String> = pairs.iter().map(|(v, _)| v.clone()).collect();
            let searchable = labels.len() > 6;
            let state = cx.new(|cx| {
                SelectState::new(SearchableVec::new(labels.clone()), index, window, cx)
                    .searchable(searchable)
            });
            cx.subscribe(
                &state,
                move |app, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event
                        && let Some(pos) = labels.iter().position(|v| v == label)
                        && let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id)
                    {
                        tab.apply(key, &values[pos]);
                        cx.notify();
                    }
                },
            )
            .detach();
            self.active()
                .inspector
                .selects
                .insert(key, (pairs, state.clone()));
            state
        };

        Select::new(&state)
            .small()
            .accessibility_label(param.label())
            .disabled(self.tab().running())
            .into_any_element()
    }

    fn ensure_slider(
        &mut self,
        key: &'static str,
        min: u32,
        max: u32,
        target: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SliderState> {
        let clamped = target.clamp(min as f32, max as f32);
        if let Some(slider) = self.tab().inspector.sliders.get(key).cloned() {
            let last_target = self.tab().inspector.slider_targets.get(key).copied();
            if self.tab().inspector.dragging_slider != Some(key)
                && last_target.is_none_or(|prev| (prev - clamped).abs() >= 0.5)
            {
                slider.update(cx, |s, cx| s.set_value(clamped, window, cx));
                self.active().inspector.slider_targets.insert(key, clamped);
            }
            return slider;
        }

        let tab_id = self.tab().id;
        let state = cx.new(|_| {
            SliderState::new()
                .min(min as f32)
                .max(max as f32)
                .step(1.)
                .default_value(clamped)
        });
        self.active().inspector.slider_targets.insert(key, clamped);
        cx.subscribe_in(
            &state,
            window,
            move |app, _, event: &SliderEvent, window, cx| {
                let Some(tab) = app.tabs.iter_mut().find(|t| t.id == tab_id) else {
                    return;
                };
                if tab.running() {
                    return;
                }
                match event {
                    SliderEvent::Change(val) => {
                        let n = val.start().round() as u32;
                        tab.inspector.dragging_slider = Some(key);
                        tab.inspector.slider_preview.insert(key, n);
                        if let Some(input) = tab.inspector.inputs.get(key).cloned() {
                            input.update(cx, |s, cx| s.set_value(n.to_string(), window, cx));
                        }
                        cx.notify();
                    }
                    SliderEvent::Release(val) => {
                        let n = val.start().round() as u32;
                        tab.inspector.dragging_slider = None;
                        tab.inspector.slider_preview.remove(key);
                        tab.inspector.slider_targets.insert(key, n as f32);
                        if let Some(input) = tab.inspector.inputs.get(key).cloned() {
                            input.update(cx, |s, cx| s.set_value(n.to_string(), window, cx));
                        }
                        tab.apply(key, &n.to_string());
                        cx.notify();
                    }
                }
            },
        )
        .detach();
        self.active().inspector.sliders.insert(key, state.clone());
        state
    }

    fn effective_quality_with_preview(&self) -> Option<Quality> {
        let tab = self.tab();
        let settings = tab.settings.as_ref()?;
        let plan = tab.plan.as_deref();
        if let Some((&preview_key, &preview_val)) = tab.inspector.slider_preview.iter().next() {
            let mut preview_settings = settings.clone();
            if preview_settings
                .change(preview_key, &preview_val.to_string())
                .is_ok()
            {
                return preview_settings.effective_quality_preset(plan);
            }
        }
        settings.effective_quality_preset(plan)
    }

    fn render_field(
        &mut self,
        param: Parameter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = param.key;
        let label = param.label();
        let busy = self.tab().running();
        let settings = self.tab().settings.as_ref().unwrap();
        let raw_value = settings.value(key).to_owned();
        let overridden = settings.is_overridden(key);
        let choices = param.choices(settings);
        let effective = settings.effective_display(key, self.tab().plan.as_deref());

        let mut row = h_flex()
            .w_full()
            .gap_1()
            .child(div().w(px(94.)).flex_none().child(label.clone()));
        let mut block = v_flex().w_full().gap_1();

        match param.kind {
            Kind::Quality => {
                let active_preset = self.effective_quality_with_preview();
                let mut header = h_flex().justify_between().items_center().child(label);
                if active_preset.is_none() {
                    header = header.child(
                        div()
                            .id("quality-custom-badge")
                            .test_support()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(accent(cx).opacity(0.14))
                            .text_color(accent(cx))
                            .text_xs()
                            .child(tr("inspector.custom_quality")),
                    );
                }
                let mut segment = h_flex().w_full().gap_1();
                for choice in choices {
                    let selected = active_preset.is_some_and(|q| q.as_str() == choice);
                    segment = segment.child(
                        Button::new(choice)
                            .small()
                            .flex_1()
                            .label(option_label(key, choice))
                            .selected(selected)
                            .disabled(busy)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.active().apply(key, choice);
                                cx.notify();
                            })),
                    );
                }
                block = block.child(header);
                row = segment;
            }
            Kind::Size | Kind::Number(..) | Kind::Fps(_) => {
                let is_numeric_locked =
                    overridden && raw_value != "auto" && raw_value != "original";
                let display_value =
                    if let Some(&preview) = self.tab().inspector.slider_preview.get(key) {
                        preview.to_string()
                    } else if is_numeric_locked {
                        raw_value
                    } else {
                        String::new()
                    };
                let placeholder = effective.placeholder();
                let input =
                    self.ensure_text_input(key, display_value, placeholder.clone(), window, cx);
                row = row.child(
                    div().min_w_0().flex_1().child(
                        NumberInput::new(&input)
                            .small()
                            .accessibility_label(label)
                            .placeholder(placeholder)
                            .disabled(busy),
                    ),
                );

                let has_mode_menu = matches!(param.kind, Kind::Size | Kind::Fps(true));
                if has_mode_menu {
                    let weak = cx.weak_entity();
                    let mode_id = SharedString::from(format!("mode-{key}"));
                    row = row.child(
                        Button::new(mode_id)
                            .ghost()
                            .small()
                            .icon(icon("chevron-down"))
                            .tooltip(tr("inspector.choose_mode"))
                            .disabled(busy)
                            .dropdown_menu(move |mut menu, _, _| {
                                for (val, title_key) in
                                    [("auto", "options.auto"), ("original", "options.original")]
                                {
                                    let weak = weak.clone();
                                    menu = menu.item(PopupMenuItem::new(tr(title_key)).on_click(
                                        move |_, _, cx| {
                                            let _ = weak.update(cx, |app, cx| {
                                                let tab = app.active();
                                                tab.inspector.clear_field_state(key);
                                                tab.apply(key, val);
                                                cx.notify();
                                            });
                                        },
                                    ));
                                }
                                menu
                            }),
                    );
                } else if overridden {
                    let reset_id = SharedString::from(format!("reset-{key}"));
                    row = row.child(
                        icon_button(reset_id, "rotate-ccw", tr("inspector.restore_default"))
                            .disabled(busy)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.active().reset_field(key);
                                cx.notify();
                            })),
                    );
                }

                if key == "loop" {
                    block = block.child(row);
                    row = h_flex().pl(px(109.)).child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr("inspector.loops_hint")),
                    );
                } else if let Kind::Number(min, max) = param.kind
                    && max <= 100
                {
                    let target = self
                        .tab()
                        .inspector
                        .slider_preview
                        .get(key)
                        .map(|&v| v as f32)
                        .or_else(|| effective.numeric().map(|v| v as f32))
                        .unwrap_or(((min + max) / 2) as f32);
                    let slider = self.ensure_slider(key, min, max, target, window, cx);
                    let (left_caption, right_caption) = if matches!(key, "crf" | "qscale") {
                        (
                            tr("inspector.slider_higher_quality"),
                            tr("inspector.slider_smaller_file"),
                        )
                    } else {
                        (
                            tr("inspector.slider_smaller_file"),
                            tr("inspector.slider_higher_quality"),
                        )
                    };
                    block = block.child(row);
                    row = v_flex()
                        .w_full()
                        .child(
                            div()
                                .id(SharedString::from(format!("slider-wrap-{key}")))
                                .test_support()
                                .w_full()
                                .child(Slider::new(&slider).disabled(busy)),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(left_caption)
                                .child(right_caption),
                        );
                }
            }
            _ => {
                let mut values: Vec<String> = choices.into_iter().map(str::to_owned).collect();
                if matches!(param.kind, Kind::Encoder) {
                    values.push("auto".into());
                    if let Some(plan) = &self.tab().plan {
                        values.extend(plan.available.clone());
                    }
                }
                row =
                    row.child(div().flex_1().min_w_0().child(
                        self.render_select(param, raw_value, values, &effective, window, cx),
                    ));
            }
        }

        block.child(row).children(self.field_error(key, cx))
    }

    pub fn render_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tool = self.tab().tool().unwrap();
        let map = tool.map();
        let busy = self.tab().running();
        let custom_dir = self.tab().inspector.custom;
        let muted = cx.theme().muted_foreground;

        let mut body = v_flex()
            .id("inspector-content")
            .test_support()
            .w_full()
            .gap_3()
            .p_4()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(tr("inspector.title")),
                    )
                    .child(
                        icon_button(
                            "collapse",
                            "panel-right-close",
                            tr("toolbar.hide_inspector"),
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            let ui = &mut app.active().inspector;
                            ui.collapsed = true;
                            ui.drawer = false;
                            cx.notify();
                        })),
                    ),
            );

        if map {
            let mut modes = h_flex().gap_1();
            for (is_folder, label_key) in [
                (false, "inspector.beside_source"),
                (true, "inspector.folder_mode"),
            ] {
                modes = modes.child(
                    Button::new(("mode", is_folder as usize))
                        .small()
                        .flex_1()
                        .label(tr(label_key))
                        .disabled(busy)
                        .selected(custom_dir == is_folder)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.active().set_output_mode(is_folder);
                            cx.notify();
                        })),
                );
            }
            body = body.child(modes);
        }

        if !map || custom_dir {
            let (key, value, placeholder, show_reset) = if map {
                let val = self
                    .tab()
                    .inspector
                    .directory
                    .as_ref()
                    .map_or(String::new(), |p| p.display().to_string());
                (
                    "directory",
                    val,
                    tr("inspector.choose_folder_placeholder"),
                    false,
                )
            } else {
                let is_custom = self.tab().is_custom_output_path();
                let inferred = if self.tab().inputs.origin.is_some() {
                    self.tab().target().display().to_string()
                } else {
                    String::new()
                };
                let (val, ph) = if is_custom {
                    (self.tab().target().display().to_string(), String::new())
                } else {
                    // Blank when no inputs; muted inferred path when inputs exist.
                    (String::new(), inferred)
                };
                ("path", val, ph, is_custom)
            };
            let label = tr("inspector.save_to");
            let input = self.ensure_text_input(key, value, placeholder, window, cx);
            let mut path_row = h_flex()
                .gap_1()
                .child(
                    div().min_w_0().flex_1().child(
                        Input::new(&input)
                            .small()
                            .aria_label(label.clone())
                            .disabled(busy),
                    ),
                )
                .child(
                    icon_button("browse", "folder-open", tr("inspector.browse"))
                        .disabled(busy)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.pick(Picker::Output, window, cx);
                        })),
                );
            if show_reset {
                path_row = path_row.child(
                    icon_button("restore", "rotate-ccw", tr("inspector.restore_auto_path"))
                        .disabled(busy)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.active().reset_field("path");
                            cx.notify();
                        })),
                );
            }
            let mut path_block = v_flex()
                .gap_1()
                .child(label)
                .child(path_row)
                .children(self.field_error(key, cx));
            if map
                && custom_dir
                && self.tab().inspector.directory.is_none()
                && !self.tab().inspector.errors.contains_key("directory")
            {
                path_block = path_block.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr("inspector.choose_folder_hint")),
                );
            }
            body = body.child(path_block);
        }

        if map {
            let label = tr("inspector.suffix");
            let (value, placeholder, suffix_overridden) = if custom_dir {
                (
                    self.tab().inspector.common.clone(),
                    tr("inspector.suffix_optional_placeholder"),
                    false,
                )
            } else {
                let beside = &self.tab().inspector.beside;
                if beside == "_processed" {
                    (String::new(), "_processed".to_owned(), false)
                } else {
                    (beside.clone(), "_processed".to_owned(), true)
                }
            };
            let input = self.ensure_text_input("suffix", value, placeholder, window, cx);
            let mut suffix_row = h_flex()
                .gap_1()
                .child(div().w(px(105.)).flex_none().child(label.clone()))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(Input::new(&input).small().aria_label(label).disabled(busy)),
                );
            if suffix_overridden {
                suffix_row = suffix_row.child(
                    icon_button(
                        "reset-suffix",
                        "rotate-ccw",
                        tr("inspector.restore_default"),
                    )
                    .disabled(busy)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.active().reset_field("suffix");
                        cx.notify();
                    })),
                );
            }
            body = body
                .child(suffix_row)
                .children(self.field_error("suffix", cx));

            if custom_dir {
                body = body.child(
                    Checkbox::new("preserve")
                        .label(tr("inspector.preserve_folders"))
                        .checked(self.tab().inspector.preserve)
                        .disabled(busy)
                        .on_change(cx.listener(|app, on: &bool, _, cx| {
                            app.active().inspector.preserve = *on;
                            app.active().set_output_mode(true);
                            cx.notify();
                        })),
                );
            }

            if let Some(plan) = &self.tab().plan
                && self.tab().inspector.valid()
                && !plan.outputs.is_empty()
            {
                let count = plan.outputs.len();
                let example = plan.outputs[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                body = body.child(
                    h_flex()
                        .id("outputs")
                        .cursor_pointer()
                        .gap_1()
                        .text_xs()
                        .text_color(accent(cx))
                        .child(icon("files"))
                        .child(div().min_w_0().flex_1().truncate().child(if count == 1 {
                            example
                        } else {
                            format!(
                                "{example} · {}",
                                t!("inspector.outputs_preview", count = count)
                            )
                        }))
                        .on_click(cx.listener(|app, _, window, cx| {
                            if let Some(plan) = &app.tab().plan {
                                app.details(
                                    plan.outputs
                                        .iter()
                                        .map(|p| p.display().to_string())
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }
        }

        body = body.child(div().border_t_1().border_color(cx.theme().border));

        for param in tool.0.parameter_spec.iter().filter(|f| !f.advanced) {
            body = body.child(self.render_field(*param, window, cx));
        }

        if self.tab().inspector.adjusted {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("inspector.incompatible_adjusted")),
            );
        }

        let open = self.tab().inspector.advanced;
        let adv_overrides = self
            .tab()
            .settings
            .as_ref()
            .map_or(0, |s| s.advanced_override_count(self.tab().plan.as_deref()));

        let mut disclosure = h_flex()
            .id("advanced")
            .test_support()
            .w_full()
            .justify_start()
            .items_center()
            .gap_1()
            .px_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_color(cx.theme().foreground)
            .hover(|s| s.bg(cx.theme().accent.opacity(0.6)))
            .child(
                icon(if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                })
                .text_color(muted),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tr("inspector.advanced_settings")),
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.active().inspector.advanced = !open;
                cx.notify();
            }));

        if !open && adv_overrides > 0 {
            disclosure = disclosure.child(
                div()
                    .px_1p5()
                    .rounded_full()
                    .bg(accent(cx).opacity(0.16))
                    .text_color(accent(cx))
                    .text_xs()
                    .child(adv_overrides.to_string()),
            );
        }

        body = body
            .child(div().border_t_1().border_color(cx.theme().border))
            .child(disclosure);

        if open {
            for param in tool.0.parameter_spec.iter().filter(|f| f.advanced) {
                let s = self.tab().settings.as_ref().unwrap();
                if !param.visible_with_plan(s, self.tab().plan.as_deref()) {
                    continue;
                }
                body = body.child(self.render_field(*param, window, cx));
            }
        }

        div()
            .id(("inspector", self.tab().id))
            .size_full()
            .overflow_y_scroll()
            .child(body)
            .into_any_element()
    }
}
