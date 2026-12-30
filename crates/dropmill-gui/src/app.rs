use crate::{
    settings::Preferences,
    state::{Action, Tab},
    theme::apply_theme,
};
use dropmill_core::{ExecutionModel, Status};
use dropmill_i18n::tr;
use dropmill_tools::{IMAGE_TO_PDF, IMAGES_EXT, Settings, TOOLS, Tool, VIDEO_EXT};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::{
    Context, FocusHandle, Focusable as _, Image, ImageFormat, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ObjectFit, ParentElement as _, PathPromptOptions, Render,
    Styled as _, StyledImage as _, Window, img, px,
};
use std::{
    collections::VecDeque,
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum Picker {
    Files,
    Folders,
    Output,
    Ffmpeg,
}

pub struct ApplicationState {
    pub tabs: Vec<Tab>,
    pub current: usize,
    pub next: usize,
    pub preferences: Preferences,
    pub tools: &'static [Tool],
}

pub struct Mill {
    pub app: ApplicationState,
    pub focus: FocusHandle,
    pub quitting: bool,
    pub wake: async_channel::Sender<()>,
    pub preview: Option<Arc<Image>>,
    pub cache: VecDeque<(PathBuf, Option<std::time::SystemTime>, Arc<Image>)>,
    pub settings_open: bool,
    pub diagnostic: Option<Result<String, String>>,
    pub checking: bool,
    pub config_error: String,
    pub width: f32,
    pub open_row_menu: Option<u64>,
    pub home_dropped_videos: Vec<PathBuf>,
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
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }

    pub fn active(&mut self) -> &mut Tab {
        &mut self.app.tabs[self.app.current]
    }

    pub fn add_tab(&mut self) {
        let mut tab = Tab::new(self.next);
        tab.runner.wake = Some(self.wake.clone());
        self.tabs.push(tab);
        self.next += 1;
        self.current = self.tabs.len() - 1;
        self.settings_open = false;
        self.home_dropped_videos.clear();
    }

    pub fn choose(&mut self, tool: Tool, cx: &mut Context<Self>) {
        let mut s = Settings::new(tool);
        s.media.directory = self.preferences.directory.clone();
        self.active().settings = Some(s);
        let staged = std::mem::take(&mut self.home_dropped_videos);
        if !staged.is_empty() && tool.0.input_spec.ffmpeg {
            self.active().launch(Action::Import(staged));
        }
        if tool.0.input_spec.ffmpeg && self.diagnostic.is_none() {
            self.check_media(cx);
        }
    }

    pub fn handle_home_drop(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut has_image = false;
        let mut has_video = false;
        for path in &paths {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                let lower = ext.to_ascii_lowercase();
                if IMAGES_EXT.contains(&lower.as_str()) {
                    has_image = true;
                } else if VIDEO_EXT.contains(&lower.as_str()) {
                    has_video = true;
                }
            }
        }
        if has_image && !has_video {
            self.choose(IMAGE_TO_PDF, cx);
            self.active().launch(Action::Import(paths));
        } else if has_video && !has_image {
            self.home_dropped_videos = paths;
        }
    }

    pub fn exit(&mut self, cx: &mut Context<Self>) {
        self.quitting = true;
        for tab in &self.tabs {
            tab.cancel();
        }
        if !self.tabs.iter().any(Tab::busy) {
            cx.quit();
        }
    }

    pub fn cleanup(&mut self) {
        let id = self.tab().id;
        self.tabs.retain(|t| !t.closing || t.busy());
        if self.tabs.is_empty() {
            self.add_tab();
        }
        self.current = self
            .tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or(self.current.min(self.tabs.len() - 1));
    }

    pub fn save_preferences(&mut self) {
        self.config_error = self
            .preferences
            .save()
            .err()
            .map_or(String::new(), |e| e.to_string());
    }

    pub fn media_dir(&mut self, directory: Option<PathBuf>, cx: &mut Context<Self>) {
        self.preferences.directory = directory.clone();
        self.save_preferences();
        for tab in &mut self.tabs {
            if let Some(s) = tab.settings.as_mut()
                && s.tool.0.input_spec.ffmpeg
            {
                s.media.directory = directory.clone();
                if !tab.running() && tab.report.status != Some(Status::Success) {
                    tab.sources.clear();
                    tab.launch(Action::Update);
                }
            }
        }
        self.check_media(cx);
    }

    pub fn check_media(&mut self, cx: &mut Context<Self>) {
        let directory = self.preferences.directory.clone();
        self.checking = true;
        self.diagnostic = None;
        let media = dropmill_media::Media {
            directory: directory.clone(),
        };
        let job = cx.background_executor().spawn(async move {
            let task = dropmill_core::Task::new(|_| {});
            let ffmpeg = media.version("ffmpeg", &task)?;
            let ffprobe = media.version("ffprobe", &task)?;
            Ok::<_, anyhow::Error>(format!("{ffmpeg}\n{ffprobe}"))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |app, cx| {
                if app.preferences.directory == directory {
                    app.checking = false;
                    app.diagnostic = Some(result.map_err(|e| format!("{e:#}")));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn pick(&mut self, what: Picker, window: &mut Window, cx: &mut Context<Self>) {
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
                if let Ok(Ok(Some(chosen))) = rx.await {
                    let _ = this.update(cx, |app, cx| {
                        if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id) {
                            tab.apply("path", &chosen.to_string_lossy());
                            tab.inspector.reset_widget("path");
                        }
                        cx.notify();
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
            prompt: Some(tr("dialog.choose").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let response = rx.await;
            let _ = this.update_in(cx, |app, window, cx| {
                let paths = match response {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => paths,
                    Ok(Ok(_)) => return,
                    _ => {
                        app.details(tr("dialog.picker_unavailable"), window, cx);
                        return;
                    }
                };
                if matches!(what, Picker::Ffmpeg) {
                    app.media_dir(Some(paths[0].clone()), cx);
                } else if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id)
                    && !tab.running()
                {
                    if matches!(what, Picker::Output) {
                        tab.apply("directory", &paths[0].to_string_lossy());
                        tab.inspector.reset_widget("directory");
                    } else {
                        tab.launch(Action::Import(paths));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn show_preview(&mut self, path: PathBuf, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |app, cx| {
                match data {
                    Ok((bytes, _, _)) => {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes));
                        app.preview = Some(image.clone());
                        app.cache.push_front((path, modified, image));
                        app.cache.truncate(8);
                    }
                    Err(e) => app.active().report.message = e.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn matching_tools(&self) -> Vec<Tool> {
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
                q.is_empty()
                    || t.0.title().to_lowercase().contains(&q)
                    || t.0.description().to_lowercase().contains(&q)
                    || t.0.id.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn toggle_panel(&mut self, window: &Window) {
        let ui = &mut self.active().inspector;
        if window.viewport_size().width < px(940.) {
            ui.drawer = !ui.drawer;
        } else {
            ui.collapsed = !ui.collapsed;
        }
    }

    pub fn is_inspector_open(&self, window: &Window) -> bool {
        let narrow = window.viewport_size().width < px(940.);
        if narrow {
            self.tab().inspector.drawer
        } else {
            !self.tab().inspector.collapsed
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if window.has_active_dialog(cx) {
            return;
        }
        let mods = event.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        if self.preview.is_some() {
            self.preview = None;
        } else if key == "escape" {
            self.settings_open = false;
            self.active().inspector.drawer = false;
            self.focus.focus(window, cx);
        } else if ctrl && key == "t" {
            self.add_tab();
            self.focus.focus(window, cx);
        } else if ctrl && key == "w" {
            self.close_tab(self.tab().id, window, cx);
        } else if ctrl && key == "tab" {
            self.current = (self.current + 1) % self.tabs.len();
            self.settings_open = false;
            self.focus.focus(window, cx);
        } else if self.settings_open {
            return;
        } else if self.tab().tool().is_none() {
            let options = self.matching_tools();
            if options.is_empty() {
                return;
            }
            let n = self.tab().highlight.min(options.len() - 1);
            match key {
                "left" if self.focus.is_focused(window) => {
                    self.active().highlight = n.saturating_sub(1);
                }
                "right" if self.focus.is_focused(window) => {
                    self.active().highlight = (n + 1).min(options.len() - 1);
                }
                "up" => self.active().highlight = n.saturating_sub(2),
                "down" => self.active().highlight = (n + 2).min(options.len() - 1),
                "enter" | "space"
                    if self.focus.is_focused(window)
                        || (key == "enter"
                            && self
                                .tab()
                                .inspector
                                .inputs
                                .get("search")
                                .is_some_and(|s| s.focus_handle(cx).is_focused(window))) =>
                {
                    self.choose(options[n], cx);
                    self.focus.focus(window, cx);
                }
                _ => return,
            }
        } else if key == "f5" {
            self.active().launch(Action::Run);
        } else if !self.focus.is_focused(window) {
            return;
        } else {
            let tab = self.active();
            match key {
                "a" if ctrl => tab.select_all(),
                "delete" | "backspace" => tab.remove(None),
                "up" | "down" if !tab.table.visible.is_empty() => {
                    let pos = tab
                        .table
                        .visible
                        .iter()
                        .position(|&i| Some(tab.inputs.files[i].id) == tab.table.cursor);
                    let next = if key == "up" {
                        pos.unwrap_or(1).saturating_sub(1)
                    } else {
                        pos.map_or(0, |n| n + 1).min(tab.table.visible.len() - 1)
                    };
                    if mods.alt
                        && let (Some(a), Some(&n)) = (tab.table.cursor, tab.table.visible.get(next))
                    {
                        tab.reorder(a, tab.inputs.files[n].id);
                    }
                    tab.select(next, mods.shift, false);
                    tab.table
                        .scroll
                        .scroll_to_item(next, gpui_kit::ScrollStrategy::Top);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let preferences = Preferences::load();
        apply_theme(&preferences, window, cx);
        cx.observe_window_appearance(window, |app, window, cx| {
            apply_theme(&app.preferences, window, cx);
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let (wake, rx) = async_channel::bounded(1);
        cx.spawn_in(window, async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update_in(cx, |app, window, cx| {
                        for tab in &mut app.tabs {
                            tab.poll();
                        }
                        app.cleanup();
                        app.import_dialog(window, cx);
                        if app.quitting && !app.tabs.iter().any(Tab::busy) {
                            cx.quit();
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut app = Self {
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
            open_row_menu: None,
            home_dropped_videos: vec![],
        };
        app.add_tab();
        app
    }
}

impl Render for Mill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = v_flex()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key_down))
            .child(self.render_tab_bar(cx));
        if self.settings_open {
            root = root.child(self.render_settings_page(cx));
        } else if self.tab().tool().is_none() {
            root = root.child(self.render_home(window, cx));
        } else {
            root = root.child(self.render_workspace(window, cx));
        }
        if let Some(image) = &self.preview {
            root = root.child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .bg(gpui_kit::black().opacity(0.56))
                    .occlude()
                    .child(
                        img(image.clone())
                            .size(px(450.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _, _, cx| {
                            app.preview = None;
                            cx.notify();
                        }),
                    ),
            );
        }
        root
    }
}
