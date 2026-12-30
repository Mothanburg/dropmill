use super::*;
use gpui_kit::component::theme::{Theme, ThemeMode};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Preferences {
    pub directory: Option<PathBuf>,
    pub language: usize,
    pub appearance: usize,
}
impl Preferences {
    fn file() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("DropMill/settings.json"))
    }
    pub fn load() -> Self {
        Self::file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn zh(&self) -> bool {
        static ZH: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            sys_locale::get_locale().is_some_and(|l| l.starts_with("zh"))
        });
        match self.language {
            1 => true,
            2 => false,
            _ => *ZH,
        }
    }
    fn save(&self) -> anyhow::Result<()> {
        let p = Self::file().ok_or_else(|| anyhow::anyhow!("No config directory"))?;
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(p, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
    pub fn theme(&self, w: &mut Window, cx: &mut App) {
        gpui_kit::component::set_locale(if self.zh() { "zh-CN" } else { "en" });
        match self.appearance {
            1 => Theme::change(ThemeMode::Light, Some(w), cx),
            2 => Theme::change(ThemeMode::Dark, Some(w), cx),
            _ => Theme::sync_system_appearance(Some(w), cx),
        }
        Theme::update(cx, |theme| {
            theme.colors.primary = gpui_kit::rgb(0x087f72).into();
            theme.colors.primary_foreground = gpui_kit::white();
            theme.radius = px(6.);
        });
    }
}
impl Mill {
    fn save(&mut self) {
        self.config_error = self
            .preferences
            .save()
            .err()
            .map_or(String::new(), |e| e.to_string())
    }
    pub fn media_dir(&mut self, directory: Option<PathBuf>, cx: &mut Context<Self>) {
        self.preferences.directory = directory.clone();
        self.save();
        for t in &mut self.tabs {
            if let Some(s) = t.settings.as_mut()
                && s.tool.0.input_spec.ffmpeg
            {
                s.media.directory = directory.clone();
                if !t.running() && t.report.status != Some(Status::Success) {
                    t.sources.clear();
                    t.launch(Action::Update)
                }
            }
        }
        self.check_media(cx)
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
            let a = media.version("ffmpeg", &task)?;
            let b = media.version("ffprobe", &task)?;
            Ok::<_, anyhow::Error>(format!("{a}\n{b}"))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |a, cx| {
                if a.preferences.directory == directory {
                    a.checking = false;
                    a.diagnostic = Some(result.map_err(|e| format!("{e:#}")));
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let mut page = v_flex().gap_4().p_6().max_w(px(740.)).w_full().child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.tr("设置", "Settings")),
                )
                .child(
                    Button::new("return")
                        .label(self.tr("完成", "Done"))
                        .on_click(cx.listener(|a, _, w, cx| {
                            a.settings_open = false;
                            a.focus.focus(w, cx);
                            cx.notify()
                        })),
                ),
        );
        for (i, (title, idx, items)) in [
            (
                self.tr("语言", "Language"),
                self.preferences.language,
                [self.tr("系统", "System"), "简体中文", "English"],
            ),
            (
                self.tr("外观", "Appearance"),
                self.preferences.appearance,
                [
                    self.tr("系统", "System"),
                    self.tr("浅色", "Light"),
                    self.tr("深色", "Dark"),
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut row = h_flex().gap_2().child(div().w(px(150.)).child(title));
            for (n, label) in items.into_iter().enumerate() {
                row = row.child(
                    Button::new(("pref", i * 3 + n))
                        .label(label)
                        .selected(n == idx)
                        .on_click(cx.listener(move |a, _, w, cx| {
                            if i == 0 {
                                a.preferences.language = n;
                                for t in &mut a.tabs {
                                    t.inspector.selects.clear();
                                    t.inspector.refresh_language();
                                }
                            } else {
                                a.preferences.appearance = n
                            }
                            a.preferences.theme(w, cx);
                            a.save();
                            cx.notify()
                        })),
                )
            }
            page = page.child(row);
        }
        let dir = self
            .preferences
            .directory
            .as_ref()
            .map_or("PATH".to_string(), |p| p.display().to_string());
        page.child(
            div()
                .border_t_1()
                .border_color(cx.theme().border)
                .pt_4()
                .child(self.tr("FFmpeg 安装目录", "FFmpeg directory")),
        )
        .child(
            h_flex()
                .gap_2()
                .child(div().flex_1().truncate().child(dir))
                .child(
                    Button::new("browse")
                        .label(self.tr("浏览", "Browse"))
                        .on_click(cx.listener(|a, _, w, cx| a.pick(Picker::Ffmpeg, w, cx))),
                )
                .child(
                    Button::new("path")
                        .label("PATH")
                        .on_click(cx.listener(|a, _, _, cx| a.media_dir(None, cx))),
                )
                .child(
                    Button::new("check")
                        .label(self.tr("检测", "Check"))
                        .disabled(self.checking)
                        .on_click(cx.listener(|a, _, _, cx| a.check_media(cx))),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(
                    self.diagnostic
                        .clone()
                        .map(|r| r.unwrap_or_else(|e| e))
                        .unwrap_or_default(),
                ),
        )
        .child(self.config_error.clone())
        .child(concat!(
            "DropMill  ",
            env!("CARGO_PKG_VERSION"),
            "    GPL-3.0-or-later"
        ))
    }
}
