#![cfg_attr(windows, windows_subsystem = "windows")]
mod panel;
mod state;
mod view;
use dropmill_core::{Inputs, Sort, Status};
use dropmill_tools::{ExecutionPlan, Quality, Rate, Settings, Size, TOOLS, Tool, ToolOptions};
use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    input::{Input, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Bounds, ClickEvent, Context, Entity, ExternalPaths, FocusHandle, Image,
    ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    PathPromptOptions, PromptLevel, Render, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img, px, size,
    uniform_list,
};
use state::*;
use std::{
    collections::{BTreeSet, VecDeque},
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
#[derive(Clone, Copy)]
enum Field {
    Name,
    Suffix,
    Size,
    Fps,
    Quality,
    Loop,
    Crf,
}
struct Edit {
    field: Field,
    input: Entity<InputState>,
    title: String,
}
struct Mill {
    tabs: Vec<Tab>,
    current: usize,
    next: usize,
    focus: FocusHandle,
    editing: Option<Edit>,
    quitting: bool,
    ffmpeg: Option<PathBuf>,
    preview: Option<Arc<Image>>,
    cache: VecDeque<(PathBuf, Arc<Image>)>,
}
impl Mill {
    fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
    fn active(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }
    fn add(&mut self) {
        self.tabs.push(Tab::new(self.next));
        self.next += 1;
        self.current = self.tabs.len() - 1;
    }
    fn choose(&mut self, tool: Tool) {
        let mut s = Settings::new(tool);
        s.media.directory = self.ffmpeg.clone();
        self.active().settings = Some(s)
    }
    fn confirm(
        &mut self,
        msg: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
        yes: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let rx = w.prompt(PromptLevel::Warning, msg, None, &["确认", "返回"], cx);
        cx.spawn(async move |this, cx| {
            if let Ok(0) = rx.await {
                let _ = this.update(cx, |a, cx| {
                    yes(a, cx);
                    cx.notify()
                });
            }
        })
        .detach()
    }
    fn request_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quitting {
            return false;
        }
        let n = self.tabs.iter().filter(|t| t.running()).count();
        if n > 0 {
            self.confirm(
                &format!("取消 {n} 个运行中的任务并退出？"),
                w,
                cx,
                |a, _| a.exit(),
            );
        } else if self.tabs.iter().any(Tab::busy) {
            self.exit()
        } else {
            cx.quit();
            return true;
        }
        false
    }
    fn exit(&mut self) {
        self.quitting = true;
        for t in &self.tabs {
            t.cancel()
        }
    }
    fn close(&mut self, id: usize, home: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let drop = move |a: &mut Self, _: &mut Context<Self>| {
            if let Some(tab) = a.tabs.iter_mut().find(|t| t.id == id) {
                tab.cancel();
                tab.closing = true;
                tab.home = home;
            }
            a.cleanup()
        };
        if tab.running() {
            self.confirm("取消任务并关闭？", w, cx, drop)
        } else if !tab.inputs.files.is_empty() && (home || tab.status.is_none()) {
            self.confirm("清空列表并放弃当前任务？", w, cx, drop)
        } else {
            drop(self, cx)
        }
    }
    fn cleanup(&mut self) {
        let current = self.tab().id;
        for t in &mut self.tabs {
            if t.closing && t.home && !t.busy() {
                *t = Tab::new(t.id)
            }
        }
        self.tabs.retain(|t| !t.closing || t.busy());
        if self.tabs.is_empty() {
            self.add()
        }
        self.current = self
            .tabs
            .iter()
            .position(|t| t.id == current)
            .unwrap_or(self.current.min(self.tabs.len() - 1));
    }
    fn pick(&mut self, what: Picker, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.tab().id;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: matches!(what, Picker::Files),
            directories: !matches!(what, Picker::Files),
            multiple: matches!(what, Picker::Files | Picker::Folders),
            prompt: Some(
                if matches!(what, Picker::Ffmpeg) {
                    "选择 FFmpeg 安装目录"
                } else {
                    "选择"
                }
                .into(),
            ),
        });
        cx.spawn_in(w, async move |this, cx| {
            let response = rx.await;
            let _ = this.update_in(cx, |a, _, cx| {
                let Some(t) = a.tabs.iter_mut().find(|t| t.id == id) else {
                    return;
                };
                let paths = match response {
                    Ok(Ok(Some(p))) if !p.is_empty() => p,
                    Ok(Ok(_)) => return,
                    _ => {
                        t.message = "无法打开选择器，可直接拖入文件".into();
                        cx.notify();
                        return;
                    }
                };
                if matches!(what, Picker::Ffmpeg) {
                    a.ffmpeg = Some(paths[0].clone());
                    for tab in &mut a.tabs {
                        if !tab.busy()
                            && let Some(s) = tab.settings.as_mut()
                        {
                            s.media.directory = a.ffmpeg.clone();
                            tab.sources.clear();
                            tab.launch(Action::Update)
                        }
                    }
                } else if !t.busy()
                    && let Some(s) = &mut t.settings
                {
                    if matches!(what, Picker::Output) {
                        t.directory = Some(paths[0].clone());
                        s.output.dir = t.directory.clone();
                        if s.tool().map() {
                            s.output.suffix = Some(t.common.clone())
                        }
                        t.launch(Action::Update)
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
        if let Some((_, image)) = self.cache.iter().find(|(p, _)| *p == path) {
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
                        a.cache.push_front((path, image));
                        a.cache.truncate(8);
                    }
                    Err(e) => a.active().message = e.to_string(),
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        let ctrl = e.keystroke.modifiers.control || e.keystroke.modifiers.platform;
        if self.editing.is_some() {
            if k == "escape" {
                self.editing = None;
                self.focus.focus(w, cx)
            } else if k == "enter" {
                self.apply(w, cx)
            } else {
                return;
            }
        } else if self.preview.is_some() {
            self.preview = None
        } else if ctrl {
            match k {
                "t" => self.add(),
                "w" => self.close(self.tab().id, false, w, cx),
                "tab" => self.current = (self.current + 1) % self.tabs.len(),
                "a" => self.active().selected = (0..self.tab().rows.len()).collect(),
                _ => return,
            }
        } else if self.tab().tool().is_none() {
            let n = self.tab().highlight;
            match k {
                "left" | "right" => self.active().highlight = n ^ 1,
                "up" | "down" => self.active().highlight = n ^ 2,
                "enter" | "space" => self.choose(TOOLS[n]),
                _ => return,
            }
        } else {
            match k {
                "delete" => {
                    let ids = self.tab().selected.clone();
                    self.active().remove(&ids)
                }
                "f5" => self.active().launch(Action::Run),
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify()
    }
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        use gpui_kit::component::theme::Theme;
        Theme::sync_system_appearance(Some(w), cx);
        cx.observe_window_appearance(w, |_, window, cx| {
            Theme::sync_system_appearance(Some(window), cx)
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(60)).await;
                if this
                    .update(cx, |a, cx| {
                        if a.tabs.iter().any(Tab::busy) {
                            for t in &mut a.tabs {
                                t.poll()
                            }
                            a.cleanup();
                            cx.notify()
                        }
                        if a.quitting && !a.tabs.iter().any(Tab::busy) {
                            cx.quit()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            tabs: vec![Tab::new(1)],
            current: 0,
            next: 2,
            focus,
            editing: None,
            quitting: false,
            ffmpeg: None,
            preview: None,
            cache: VecDeque::new(),
        }
    }
}
fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1040.), px(720.)),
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

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt;
    #[gpui_kit::test]
    async fn task_navigation(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let (view, vcx) = cx.add_window_view(Mill::new);
        vcx.run_until_parked();
        vcx.update(|w, cx| {
            w.render_frame(cx);
            w.press("down", cx);
            w.press("enter", cx);
            view.update(cx, |a, cx| {
                assert_eq!(a.tab().tool(), Some(Tool::Im2pdf));
                a.active().recursive = true;
                a.active().advanced = true;
                cx.notify()
            });
            w.render_frame(cx);
            w.press("ctrl-t", cx);
            assert_eq!(view.read(cx).tabs.len(), 2);
            assert!(view.read(cx).tab().tool().is_none());
            w.press("enter", cx);
            assert_eq!(view.read(cx).tab().tool(), Some(Tool::Vzip));
            assert!(!view.read(cx).tab().recursive);
            w.press("ctrl-tab", cx);
            assert!(view.read(cx).tab().recursive);
            w.press("ctrl-w", cx);
            w.press("ctrl-w", cx);
            assert_eq!(view.read(cx).tabs.len(), 1);
            assert!(view.read(cx).tab().tool().is_none());
        })
    }
    fn settle(tab: &mut Tab) {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while tab.busy() {
            tab.poll();
            assert!(std::time::Instant::now() < deadline, "worker timed out");
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    #[gpui_kit::test]
    async fn virtual_list_two_batches_and_parallel_tabs(cx: &mut gpui_kit::TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("测试资料");
        std::fs::create_dir(&dir).unwrap();
        let first = dir.join("000.png");
        image::RgbImage::new(6, 9).save(&first).unwrap();
        for i in 1..1000 {
            std::fs::copy(&first, dir.join(format!("{i}.png"))).unwrap();
        }
        let extra = temp.path().join("append.png");
        std::fs::copy(&first, &extra).unwrap();
        cx.update(gpui_kit::init);
        let (view, vcx) = cx.add_window_view(Mill::new);
        vcx.update(|w, cx| {
            view.update(cx, |app, cx| {
                app.choose(Tool::Im2pdf);
                app.active().launch(Action::Import(vec![dir]));
                app.active().launch(Action::Import(vec![extra]));
                settle(app.active());
                assert_eq!(app.tab().plan.as_ref().unwrap().items.len(), 1001);
                assert!(app.tab().inputs.files[1000].path.ends_with("append.png"));
                cx.notify()
            });
            w.render_frame(cx);
            w.press("f5", cx);
            w.press("ctrl-t", cx);
            view.update(cx, |app, cx| {
                assert!(app.tabs[0].running());
                app.choose(Tool::Im2pdf);
                app.active().launch(Action::Import(vec![first]));
                settle(app.active());
                app.active().launch(Action::Run);
                settle(app.active());
                settle(&mut app.tabs[0]);
                for tab in &app.tabs {
                    assert_eq!(tab.status, Some(Status::Success), "{}", tab.message);
                }
                let output =
                    |tab: &Tab| tab.rows[0].result.as_ref().unwrap().output.clone().unwrap();
                assert_ne!(output(&app.tabs[0]), output(&app.tabs[1]));
                cx.notify()
            });
            w.render_frame(cx);
            w.press("ctrl-tab", cx);
            w.render_frame(cx);
            assert_eq!(view.read(cx).tab().rows.len(), 1001);
        });
    }

    #[gpui_kit::test]
    async fn manual_text_entry_and_cancel(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let (view, vcx) = cx.add_window_view(Mill::new);
        vcx.update(|w, cx| {
            view.update(cx, |app, cx| {
                app.choose(Tool::Im2pdf);
                app.edit(Field::Name, "文件名", String::new(), w, cx);
                cx.notify();
            });
            w.render_frame(cx);
            w.input("我的文档", cx);
            w.press("enter", cx);
            assert_eq!(
                view.read(cx)
                    .tab()
                    .settings
                    .as_ref()
                    .unwrap()
                    .output
                    .name
                    .as_deref(),
                Some("我的文档")
            );
            view.update(cx, |app, cx| {
                app.edit(Field::Size, "尺寸", "900".into(), w, cx);
                cx.notify()
            });
            w.render_frame(cx);
            w.press("escape", cx);
            assert_eq!(
                view.read(cx).tab().settings.as_ref().unwrap().size,
                Size::Auto
            );
        });
    }
}
