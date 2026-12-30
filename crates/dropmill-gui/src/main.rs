#![cfg_attr(windows, windows_subsystem = "windows")]
use gpui_kit::TestSupportExt as _;
mod dialogs;
mod panel;
mod settings;
mod state;
mod table;
#[cfg(all(test, feature = "test-support"))]
mod tests;
mod view;
use dropmill_core::{ExecutionModel, Inputs, Label, Phase, Sort, Status};
use dropmill_tools::{Column, ExecutionPlan, Kind, Settings, TOOLS, Tool};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState, NumberInput},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, Div, Entity, ExternalPaths,
    FocusHandle, Focusable as _, FontWeight, Image, ImageFormat, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, PathPromptOptions, Render,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, img, prelude::FluentBuilder as _, px, size, uniform_list,
};
use panel::InspectorState;
use settings::Preferences;
use state::*;
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Copy)]
enum Picker {
    Files,
    Folders,
    Output,
    Ffmpeg,
}
struct ApplicationState {
    tabs: Vec<Tab>,
    current: usize,
    next: usize,
    preferences: Preferences,
    tools: &'static [Tool],
}
struct Mill {
    app: ApplicationState,
    focus: FocusHandle,
    quitting: bool,
    wake: async_channel::Sender<()>,
    preview: Option<Arc<Image>>,
    cache: VecDeque<(PathBuf, Option<std::time::SystemTime>, Arc<Image>)>,
    settings_open: bool,
    diagnostic: Option<Result<String, String>>,
    checking: bool,
    config_error: String,
    width: f32,
    resizing: bool,
}
impl Deref for Mill {
    type Target = ApplicationState;
    fn deref(&self) -> &ApplicationState {
        &self.app
    }
}
impl DerefMut for Mill {
    fn deref_mut(&mut self) -> &mut ApplicationState {
        &mut self.app
    }
}
impl Mill {
    fn zh(&self) -> bool {
        self.preferences.zh()
    }
    fn tr(&self, zh: &'static str, en: &'static str) -> &'static str {
        Label(zh, en).get(self.zh())
    }
    fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
    fn active(&mut self) -> &mut Tab {
        &mut self.app.tabs[self.app.current]
    }
    fn add(&mut self) {
        let mut tab = Tab::new(self.next);
        tab.runner.wake = Some(self.wake.clone());
        self.tabs.push(tab);
        self.next += 1;
        self.current = self.tabs.len() - 1;
        self.settings_open = false;
    }
    fn choose(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let mut s = Settings::new(tool);
        s.media.directory = self.preferences.directory.clone();
        self.active().settings = Some(s);
        if tool.0.input_spec.ffmpeg && self.diagnostic.is_none() {
            self.check_media(cx)
        }
    }
    fn exit(&mut self, cx: &mut Context<Self>) {
        self.quitting = true;
        for t in &self.tabs {
            t.cancel()
        }
        if !self.tabs.iter().any(Tab::busy) {
            cx.quit()
        }
    }
    fn cleanup(&mut self) {
        let id = self.tab().id;
        self.tabs.retain(|t| !t.closing || t.busy());
        if self.tabs.is_empty() {
            self.add()
        }
        self.current = self
            .tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or(self.current.min(self.tabs.len() - 1));
    }
    fn pick(&mut self, what: Picker, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.tab().id;
        if matches!(what, Picker::Output) && self.tab().tool().is_some_and(|t| !t.map()) {
            let path = self.tab().target();
            let rx = cx.prompt_for_new_path(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(std::path::Path::new(".")),
                path.file_name().and_then(|p| p.to_str()),
            );
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(p))) = rx.await {
                    let _ = this.update(cx, |a, cx| {
                        if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) {
                            t.apply("path", &p.to_string_lossy());
                            t.inspector.inputs.remove("path");
                        }
                        cx.notify()
                    });
                }
            })
            .detach();
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: matches!(what, Picker::Files),
            directories: !matches!(what, Picker::Files),
            multiple: matches!(what, Picker::Files | Picker::Folders),
            prompt: Some(self.tr("选择", "Choose").into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let response = rx.await;
            let _ = this.update_in(cx, |a, w, cx| {
                let paths = match response {
                    Ok(Ok(Some(p))) if !p.is_empty() => p,
                    Ok(Ok(_)) => return,
                    _ => {
                        a.details(a.tr("选择器不可用", "Picker unavailable").into(), w, cx);
                        return;
                    }
                };
                if matches!(what, Picker::Ffmpeg) {
                    a.media_dir(Some(paths[0].clone()), cx)
                } else if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id)
                    && !t.running()
                {
                    if matches!(what, Picker::Output) {
                        t.apply("directory", &paths[0].to_string_lossy());
                        t.inspector.inputs.remove("directory");
                    } else {
                        t.launch(Action::Import(paths))
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn show(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let modified = path.metadata().and_then(|m| m.modified()).ok();
        if let Some((_, _, image)) = self
            .cache
            .iter()
            .find(|(p, stamp, _)| *p == path && *stamp == modified)
        {
            self.preview = Some(image.clone());
            return;
        }
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let data = executor
                .spawn({
                    let path = path.clone();
                    async move {
                        let ctx = dropmill_core::Task::new(|_| {});
                        let _slot = dropmill_core::IMAGES.acquire(&ctx, None)?;
                        dropmill_media::jpeg(&path, 720, 82)
                    }
                })
                .await;
            let _ = this.update(cx, |a, cx| {
                match data {
                    Ok((bytes, _, _)) => {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes));
                        a.preview = Some(image.clone());
                        a.cache.push_front((path, modified, image));
                        a.cache.truncate(8);
                    }
                    Err(e) => a.active().report.message = e.to_string(),
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn matching(&self) -> Vec<Tool> {
        let q = self.tab().query.to_lowercase();
        [ExecutionModel::Map, ExecutionModel::Reduce]
            .into_iter()
            .flat_map(|model| {
                self.tools
                    .iter()
                    .copied()
                    .filter(move |t| t.0.model == model)
            })
            .filter(|t| {
                [t.0.title.0, t.0.title.1, t.0.id]
                    .iter()
                    .any(|x| x.to_lowercase().contains(&q))
            })
            .collect()
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        if w.has_active_dialog(cx) {
            return;
        }
        let m = e.keystroke.modifiers;
        let ctrl = m.control || m.platform;
        if self.preview.is_some() {
            self.preview = None
        } else if k == "escape" {
            self.settings_open = false;
            self.active().inspector.drawer = false;
            self.focus.focus(w, cx)
        } else if ctrl && k == "t" {
            self.add();
            self.focus.focus(w, cx)
        } else if ctrl && k == "w" {
            self.close(self.tab().id, w, cx)
        } else if ctrl && k == "tab" {
            self.current = (self.current + 1) % self.tabs.len();
            self.settings_open = false;
            self.focus.focus(w, cx)
        } else if self.settings_open {
            return;
        } else if self.tab().tool().is_none() {
            let options = self.matching();
            if options.is_empty() {
                return;
            }
            let n = self.tab().highlight.min(options.len() - 1);
            match k {
                "left" if self.focus.is_focused(w) => self.active().highlight = n.saturating_sub(1),
                "right" if self.focus.is_focused(w) => {
                    self.active().highlight = (n + 1).min(options.len() - 1)
                }
                "up" => self.active().highlight = n.saturating_sub(2),
                "down" => self.active().highlight = (n + 2).min(options.len() - 1),
                "enter" | "space"
                    if self.focus.is_focused(w)
                        || (k == "enter"
                            && self
                                .tab()
                                .inspector
                                .inputs
                                .get("search")
                                .is_some_and(|s| s.focus_handle(cx).is_focused(w))) =>
                {
                    self.choose(options[n], cx);
                    self.focus.focus(w, cx)
                }
                _ => return,
            }
        } else if k == "f5" {
            self.active().launch(Action::Run)
        } else if !self.focus.is_focused(w) {
            return;
        } else {
            let t = self.active();
            match k {
                "a" if ctrl => t.select_all(),
                "delete" | "backspace" => t.remove(None),
                "up" | "down" if !t.table.visible.is_empty() => {
                    let pos = t
                        .table
                        .visible
                        .iter()
                        .position(|&i| Some(t.inputs.files[i].id) == t.table.cursor);
                    let next = if k == "up" {
                        pos.unwrap_or(1).saturating_sub(1)
                    } else {
                        pos.map_or(0, |n| n + 1).min(t.table.visible.len() - 1)
                    };
                    if m.alt
                        && let (Some(a), Some(&n)) = (t.table.cursor, t.table.visible.get(next))
                    {
                        t.reorder(a, t.inputs.files[n].id)
                    }
                    t.select(next, m.shift, false);
                    t.table
                        .scroll
                        .scroll_to_item(next, gpui_kit::ScrollStrategy::Top);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify()
    }
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let preferences = Preferences::load();
        preferences.theme(w, cx);
        cx.observe_window_appearance(w, |a, w, cx| a.preferences.theme(w, cx))
            .detach();
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let (wake, rx) = async_channel::bounded(1);
        cx.spawn_in(w, async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update_in(cx, |a, w, cx| {
                        for t in &mut a.tabs {
                            t.poll()
                        }
                        a.cleanup();
                        a.import_dialog(w, cx);
                        if a.quitting && !a.tabs.iter().any(Tab::busy) {
                            cx.quit()
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut a = Self {
            app: ApplicationState {
                tabs: vec![],
                current: 0,
                next: 1,
                preferences,
                tools: TOOLS,
            },
            focus,
            quitting: false,
            wake,
            preview: None,
            cache: VecDeque::new(),
            settings_open: false,
            diagnostic: None,
            checking: false,
            config_error: String::new(),
            width: 320.,
            resizing: false,
        };
        a.add();
        a
    }
}
fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1120.), px(760.)),
                    cx,
                ))),
                window_min_size: Some(size(px(790.), px(520.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("DropMill".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let open = gpui_kit::open_window(opts, cx, |window, cx| {
                let entity = cx.new(|cx| Mill::new(window, cx));
                let weak = entity.downgrade();
                window.on_window_should_close(cx, move |w, cx| {
                    weak.upgrade()
                        .is_none_or(|a| a.update(cx, |a, cx| a.request_exit(w, cx)))
                });
                entity
            });
            cx.spawn(async move |_| {
                if let Err(e) = open.await {
                    tracing::error!("{e:#}");
                    std::process::exit(1)
                }
            })
            .detach()
        });
}
