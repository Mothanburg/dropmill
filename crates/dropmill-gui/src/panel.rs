use super::*;

use gpui_kit::component::{
    IndexPath,
    checkbox::Checkbox,
    select::{SearchableVec, Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
};
use view::{icon, small_icon};
type Choices = Entity<SelectState<SearchableVec<String>>>;
#[derive(Default)]
pub struct InspectorState {
    pub inputs: HashMap<&'static str, Entity<InputState>>,
    pub selects: HashMap<&'static str, (Vec<String>, Choices)>,
    sliders: HashMap<&'static str, Entity<SliderState>>,
    pub pending: HashMap<&'static str, u64>,
    revision: u64,
    errors: HashMap<&'static str, String>,
    pub advanced: bool,
    pub collapsed: bool,
    pub drawer: bool,
    directory: Option<PathBuf>,
    beside: String,
    common: String,
    preserve: bool,
    custom: bool,
    adjusted: bool,
}
impl InspectorState {
    pub fn initial() -> Self {
        Self {
            beside: "_processed".into(),
            ..Self::default()
        }
    }
    pub fn valid(&self) -> bool {
        self.pending.is_empty()
            && self.errors.is_empty()
            && (!self.custom || self.directory.is_some())
    }
    pub fn refresh_language(&mut self) {
        self.inputs
            .retain(|k, _| self.pending.contains_key(k) || self.errors.contains_key(k));
    }
    fn reset(&mut self, k: &str) {
        self.inputs.remove(k);
        self.sliders.remove(k);
        self.pending.remove(k);
        self.errors.remove(k);
    }
}
impl Tab {
    pub fn target(&self) -> PathBuf {
        let Some(s) = &self.settings else {
            return PathBuf::new();
        };
        let dir = s.output.dir.as_ref().or(self.inputs.origin.as_ref());
        let name = s
            .output
            .name
            .as_deref()
            .or_else(|| dir?.file_name()?.to_str())
            .unwrap_or("merged");
        dir.cloned()
            .unwrap_or_default()
            .join(format!("{name}.{}", s.extension()))
    }
    fn mode(&mut self, custom: bool) {
        if self.running() {
            return;
        }
        let ui = &mut self.inspector;
        ui.custom = custom;
        let s = self.doc.settings.as_mut().unwrap();
        ui.reset("suffix");
        ui.reset("directory");
        s.output.dir = if custom { ui.directory.clone() } else { None };
        s.output.suffix = Some(if custom {
            ui.common.clone()
        } else {
            ui.beside.clone()
        });
        s.output.preserve = custom && ui.preserve;
        if custom && ui.directory.is_none() {
            ui.errors.insert("directory", "Choose a folder".into());
        }
        self.modified = true;
        self.launch(Action::Update)
    }
    pub fn apply(&mut self, k: &'static str, v: &str) {
        if self.running() {
            return;
        }
        self.modified = true;
        let ui = &mut self.inspector;
        ui.pending.remove(k);
        let s = self.doc.settings.as_mut().unwrap();
        let result = match k {
            "path" if v.is_empty() => {
                s.output = Default::default();
                Ok(false)
            }
            "path" => s.set_path(std::path::Path::new(v), true),
            "directory" => {
                let p = PathBuf::from(v);
                if v.trim().is_empty() || p.is_file() {
                    Err(anyhow::anyhow!("Choose a folder"))
                } else {
                    ui.directory = Some(p.clone());
                    s.output.dir = Some(p);
                    Ok(false)
                }
            }
            "suffix" => {
                if dropmill_core::valid_name(v) || (ui.custom && v.is_empty()) {
                    if ui.custom {
                        ui.common = v.into()
                    } else {
                        ui.beside = v.into()
                    }
                    s.output.suffix = Some(v.into());
                    Ok(false)
                } else {
                    Err(anyhow::anyhow!("Invalid filename suffix"))
                }
            }
            _ => s.change(k, v),
        };
        match result {
            Ok(adjusted) => {
                ui.errors.remove(k);
                ui.adjusted = adjusted;
                if k == "format" {
                    ui.reset("path")
                }
                if adjusted {
                    for key in ["crf", "bitrate", "qscale"] {
                        if k != key {
                            ui.reset(key)
                        }
                    }
                }
                if k == "quality" {
                    ui.sliders.clear()
                }
                self.launch(Action::Update)
            }
            Err(e) => {
                ui.errors.insert(k, format!("{e:#}"));
            }
        }
    }
}
fn option(v: &str, zh: bool) -> String {
    match v {
        "h264" => "H.264 / AVC",
        "h265" => "H.265 / HEVC",
        "mpeg4" => "MPEG-4 Part 2",
        "ts" => "MPEG-TS",
        "mp4" | "mov" | "mkv" | "avi" | "mp3" | "aac" => return v.to_uppercase(),
        "auto" => Label("自动", "Auto").get(zh),
        "none" => Label("无音频", "No audio").get(zh),
        "small" => Label("小体积", "Small").get(zh),
        "balanced" => Label("均衡", "Balanced").get(zh),
        "high" => Label("高质量", "High").get(zh),
        "portrait" => Label("竖向", "Portrait").get(zh),
        "landscape" => Label("横向", "Landscape").get(zh),
        "default" if zh => "默认",
        "picture" if zh => "图片",
        "drawing" if zh => "绘画",
        "photo" if zh => "照片",
        "icon" if zh => "图标",
        "text" if zh => "文字",
        _ => v,
    }
    .to_string()
}
impl Mill {
    pub fn text_input(
        &mut self,
        key: &'static str,
        value: String,
        placeholder: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = self.tab().inspector.inputs.get(key) {
            if !self.tab().inspector.pending.contains_key(key)
                && !self.tab().inspector.errors.contains_key(key)
                && input.read(cx).value() != value
                && !input.focus_handle(cx).is_focused(w)
            {
                self.active().inspector.inputs.remove(key);
            } else {
                return input.clone();
            }
        }
        let id = self.tab().id;
        let kind = self
            .tab()
            .settings
            .as_ref()
            .and_then(|s| s.field(key))
            .map(|f| f.kind);
        let input = cx.new(|cx| {
            let input = InputState::new(w, cx)
                .placeholder(placeholder)
                .default_value(value);
            match kind {
                Some(Kind::Number(lo, hi)) => input.min(lo.into()).max(hi.into()).step(1.),
                Some(Kind::Size) => input.min(2.).max(32768.).step(2.),
                Some(Kind::Fps(_)) => input.min(0.001).max(240.).step(1.),
                _ => input,
            }
        });
        cx.subscribe(&input, move |a, input, e: &InputEvent, cx| {
            if !matches!(
                e,
                InputEvent::Change | InputEvent::PressEnter { .. } | InputEvent::Blur
            ) {
                return;
            }
            let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            if t.inspector.inputs.get(key) != Some(&input) || t.running() {
                return;
            }
            let value = input.read(cx).value().to_string();
            if key == "search" {
                t.query = value;
                t.highlight = 0;
                cx.notify();
                return;
            }
            if !matches!(e, InputEvent::Change) {
                if t.inspector.pending.contains_key(key) {
                    t.apply(key, &value)
                }
                cx.notify();
                return;
            }
            t.inspector.revision += 1;
            let version = t.inspector.revision;
            t.inspector.pending.insert(key, version);
            t.modified = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(260))
                    .await;
                let _ = this.update(cx, |a, cx| {
                    if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id)
                        && t.inspector.pending.get(key) == Some(&version)
                    {
                        t.apply(key, &value);
                        cx.notify()
                    }
                });
            })
            .detach()
        })
        .detach();
        self.active().inspector.inputs.insert(key, input.clone());
        input
    }
    fn error(&self, k: &str, cx: &App) -> Option<Div> {
        self.tab().inspector.errors.get(k).map(|e| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(if self.zh() {
                    match k {
                        "directory" => "请选择有效目录".into(),
                        "suffix" => "请填写有效的文件名后缀".into(),
                        "path" => "请检查路径与扩展名".into(),
                        _ => e.clone(),
                    }
                } else {
                    e.clone()
                })
        })
    }
    fn select(
        &mut self,
        f: dropmill_tools::Parameter,
        value: String,
        mut choices: Vec<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = self.tab().id;
        let k = f.key;
        let zh = self.zh();
        if !choices.contains(&value) {
            choices.push(value.clone());
        }
        let index = choices.iter().position(|v| v == &value).map(IndexPath::new);
        let labels = choices.iter().map(|s| option(s, zh)).collect::<Vec<_>>();
        let state = if let Some((items, state)) = self.tab().inspector.selects.get(k)
            && *items == choices
            && state.read(cx).selected_value() == Some(&option(&value, zh))
        {
            state.clone()
        } else {
            let search = labels.len() > 6;
            let state = cx.new(|cx| {
                SelectState::new(SearchableVec::new(labels.clone()), index, w, cx)
                    .searchable(search)
            });
            let values = choices.clone();
            cx.subscribe(
                &state,
                move |a, _, e: &SelectEvent<SearchableVec<String>>, cx| {
                    if let SelectEvent::Confirm(Some(label)) = e
                        && let Some(i) = labels.iter().position(|v| v == label)
                        && let Some(t) = a.tabs.iter_mut().find(|t| t.id == id)
                    {
                        t.apply(k, &values[i]);
                        cx.notify()
                    }
                },
            )
            .detach();
            self.active()
                .inspector
                .selects
                .insert(k, (choices, state.clone()));
            state
        };
        Select::new(&state)
            .small()
            .accessibility_label(f.label.get(zh))
            .disabled(self.tab().running())
            .into_any_element()
    }
    fn field(
        &mut self,
        f: dropmill_tools::Parameter,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let k = f.key;
        let zh = self.zh();
        let label = f.label.get(zh);
        let busy = self.tab().running();
        let s = self.tab().settings.as_ref().unwrap();
        let v = s.value(k).to_owned();
        let choices = f.choices(s);
        let mut row = h_flex()
            .w_full()
            .gap_1()
            .child(div().w(px(105.)).flex_none().child(label));
        let mut block = v_flex().w_full().gap_1();
        match f.kind {
            Kind::Quality => {
                let mut segment = h_flex().w_full().gap_1();
                for c in choices {
                    segment = segment.child(
                        Button::new(c)
                            .small()
                            .flex_1()
                            .label(option(c, zh))
                            .selected(c == v)
                            .disabled(busy)
                            .on_click(cx.listener(move |a, _, _, cx| {
                                a.active().apply(k, c);
                                cx.notify()
                            })),
                    )
                }
                block = block.child(label);
                row = segment;
            }
            Kind::Size | Kind::Number(..) | Kind::Fps(_) => {
                let placeholder = match v.as_str() {
                    "original" => self.tr("原始", "Original"),
                    _ => self.tr("自动", "Auto"),
                };
                let numeric = v.parse::<u32>().ok();
                let input = self.text_input(
                    k,
                    if v == "auto" || v == "original" {
                        String::new()
                    } else {
                        v.clone()
                    },
                    placeholder,
                    w,
                    cx,
                );
                row = row.child(
                    div().min_w_0().flex_1().child(
                        NumberInput::new(&input)
                            .small()
                            .accessibility_label(label)
                            .placeholder(placeholder)
                            .disabled(busy),
                    ),
                );
                let original = matches!(f.kind, Kind::Size | Kind::Fps(true));
                let auto = f.default == "auto" || original;
                let id = gpui_kit::SharedString::from(format!("reset-{k}"));
                let reset = if auto { "auto" } else { f.default };
                let restore = Button::new(id)
                    .ghost()
                    .small()
                    .icon(icon(if original {
                        "chevron-down"
                    } else {
                        "rotate-ccw"
                    }))
                    .tooltip(self.tr("恢复默认值", "Restore default"))
                    .disabled(busy);
                if original {
                    let weak = cx.weak_entity();
                    row = row.child(restore.dropdown_menu(move |mut m, _, _| {
                        for (v, title) in [
                            ("auto", Label("自动", "Automatic")),
                            ("original", Label("原始", "Original")),
                        ] {
                            let weak = weak.clone();
                            m = m.item(PopupMenuItem::new(title.get(zh)).on_click(
                                move |_, _, cx| {
                                    let _ = weak.update(cx, |a, cx| {
                                        let t = a.active();
                                        t.inspector.reset(k);
                                        t.apply(k, v);
                                        cx.notify()
                                    });
                                },
                            ))
                        }
                        m
                    }))
                } else {
                    row = row.child(restore.on_click(cx.listener(move |a, _, _, cx| {
                        let t = a.active();
                        t.inspector.reset(k);
                        t.apply(k, reset);
                        cx.notify()
                    })))
                }
                if let Kind::Number(min, max) = f.kind
                    && max <= 100
                {
                    let n = numeric
                        .or_else(|| {
                            let item = self
                                .tab()
                                .plan
                                .as_ref()?
                                .items
                                .iter()
                                .find(|i| i.source.error.is_none())?;
                            match k {
                                "crf" => item.encoding.as_ref()?.crf,
                                "qscale" => item.encoding.as_ref()?.qscale,
                                _ => item.quality,
                            }
                            .map(u32::from)
                        })
                        .unwrap_or(max / 2)
                        .clamp(min, max);
                    let slider = if let Some(s) = self.tab().inspector.sliders.get(k)
                        && s.read(cx).value().start() as u32 == n
                    {
                        s.clone()
                    } else {
                        let id = self.tab().id;
                        let state = cx.new(|_| {
                            SliderState::new()
                                .min(min as f32)
                                .max(max as f32)
                                .step(1.)
                                .default_value(n as f32)
                        });
                        cx.subscribe(&state, move |a, _, event: &SliderEvent, cx| {
                            if let SliderEvent::Release(value) = event
                                && let Some(t) = a.tabs.iter_mut().find(|t| t.id == id)
                                && !t.running()
                            {
                                t.inspector.reset(k);
                                t.apply(k, &(value.start() as u32).to_string());
                                cx.notify()
                            }
                        })
                        .detach();
                        self.active().inspector.sliders.insert(k, state.clone());
                        state
                    };
                    if !busy {
                        block = block.child(row);
                        row = h_flex().w_full().child(Slider::new(&slider));
                    }
                }
            }
            _ => {
                let mut values: Vec<_> = choices.into_iter().map(str::to_owned).collect();
                if matches!(f.kind, Kind::Encoder) {
                    values.push("auto".into());
                    if let Some(p) = &self.tab().plan {
                        values.extend(p.available.clone())
                    }
                }
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.select(f, v, values, w, cx)),
                )
            }
        }
        block.child(row).children(self.error(k, cx))
    }
    pub fn panel(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tool = self.tab().tool().unwrap();
        let map = tool.map();
        let busy = self.tab().running();
        let ui = &self.tab().inspector;
        let custom = ui.custom;
        let mut body = v_flex().w_full().gap_3().p_4().child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(15.))
                        .child(self.tr("输出设置", "Output settings")),
                )
                .child(
                    small_icon(
                        "collapse",
                        "panel-right-close",
                        self.tr("收起设置", "Hide inspector"),
                    )
                    .on_click(cx.listener(|a, _, _, cx| {
                        let ui = &mut a.active().inspector;
                        ui.collapsed = true;
                        ui.drawer = false;
                        cx.notify()
                    })),
                ),
        );
        if map {
            let mut modes = h_flex().gap_1();
            for (on, label) in [
                (false, self.tr("源文件旁", "Beside source")),
                (true, self.tr("指定目录", "Folder")),
            ] {
                modes = modes.child(
                    Button::new(("mode", on as usize))
                        .small()
                        .flex_1()
                        .label(label)
                        .disabled(busy)
                        .selected(custom == on)
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.active().mode(on);
                            cx.notify()
                        })),
                )
            }
            body = body.child(modes)
        }
        if !map || custom {
            let (k, value) = if map {
                (
                    "directory",
                    ui.directory
                        .as_ref()
                        .map_or(String::new(), |p| p.display().to_string()),
                )
            } else {
                (
                    "path",
                    if self.tab().inputs.origin.is_none()
                        && self.tab().settings.as_ref().unwrap().output.name.is_none()
                    {
                        String::new()
                    } else {
                        self.tab().target().display().to_string()
                    },
                )
            };
            let label = self.tr("保存到", "Save to");
            let input = self.text_input(k, value, self.tr("自动", "Automatic"), w, cx);
            let mut path = h_flex()
                .gap_1()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(Input::new(&input).small().aria_label(label).disabled(busy)),
                )
                .child(
                    small_icon("browse", "folder-open", self.tr("浏览", "Browse"))
                        .disabled(busy)
                        .on_click(cx.listener(|a, _, w, cx| a.pick(Picker::Output, w, cx))),
                );
            if !map {
                path = path.child(
                    small_icon(
                        "restore",
                        "rotate-ccw",
                        self.tr("自动路径", "Automatic path"),
                    )
                    .disabled(busy)
                    .on_click(cx.listener(|a, _, _, cx| {
                        let t = a.active();
                        t.inspector.reset("path");
                        t.apply("path", "");
                        cx.notify()
                    })),
                )
            }
            body = body.child(
                v_flex()
                    .gap_1()
                    .child(label)
                    .child(path)
                    .children(self.error(k, cx)),
            )
        }
        if map {
            let label = self.tr("文件名后缀", "Suffix");
            let ui = &self.tab().inspector;
            let value = if custom {
                ui.common.clone()
            } else {
                ui.beside.clone()
            };
            let input = self.text_input("suffix", value, "", w, cx);
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().w(px(100.)).child(label))
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&input).small().aria_label(label).disabled(busy)),
                        ),
                )
                .children(self.error("suffix", cx));
            if custom {
                body = body.child(
                    Checkbox::new("preserve")
                        .label(self.tr("保留来源目录结构", "Preserve folders"))
                        .checked(self.tab().inspector.preserve)
                        .disabled(busy)
                        .on_change(cx.listener(|a, on: &bool, _, cx| {
                            a.active().inspector.preserve = *on;
                            a.active().mode(true);
                            cx.notify()
                        })),
                )
            }
            if let Some(p) = &self.tab().plan
                && self.tab().inspector.valid()
            {
                let example = p.outputs[0]
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                body = body.child(
                    h_flex()
                        .id("outputs")
                        .cursor_pointer()
                        .gap_1()
                        .text_xs()
                        .text_color(view::accent(cx))
                        .child(icon("files"))
                        .child(div().min_w_0().flex_1().truncate().child(example))
                        .on_click(cx.listener(|a, _, w, cx| {
                            if let Some(p) = &a.tab().plan {
                                a.details(
                                    p.outputs
                                        .iter()
                                        .map(|p| p.display().to_string())
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                    w,
                                    cx,
                                )
                            }
                        })),
                )
            }
        }
        body = body.child(div().border_t_1().border_color(cx.theme().border));
        for f in tool.0.parameter_spec.iter().filter(|f| !f.advanced) {
            body = body.child(self.field(*f, w, cx))
        }
        if self.tab().inspector.adjusted {
            body = body.child(
                div()
                    .text_xs()
                    .child(self.tr("已调整不兼容的编码设置", "Incompatible settings adjusted")),
            )
        }
        if let Some(p) = &self.tab().plan {
            let mut hints = v_flex()
                .gap_1()
                .p_2()
                .rounded_md()
                .bg(cx.theme().muted)
                .text_xs()
                .text_color(cx.theme().muted_foreground);
            for h in &p.hints {
                hints = hints.child(
                    h_flex()
                        .justify_between()
                        .child(h.0.get(self.zh()))
                        .child(h.1.clone()),
                )
            }
            if !p.hints.is_empty() {
                body = body.child(hints)
            }
        }
        let open = self.tab().inspector.advanced;
        body = body.child(
            Button::new("advanced")
                .ghost()
                .small()
                .icon(icon(if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                }))
                .label(self.tr("高级设置", "Advanced settings"))
                .on_click(cx.listener(move |a, _, _, cx| {
                    a.active().inspector.advanced = !open;
                    cx.notify()
                })),
        );
        if open {
            for f in tool.0.parameter_spec.iter().filter(|f| f.advanced) {
                let s = self.tab().settings.as_ref().unwrap();
                if !f.visible(s) {
                    continue;
                }
                body = body.child(self.field(*f, w, cx))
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
