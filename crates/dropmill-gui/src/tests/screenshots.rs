use super::{LOCALE_LOCK, fixture, mixed_fixture, settle};
use crate::{app::Mill, settings::Appearance, state::Action, theme::apply_theme};
use dropmill_core::Status;
use dropmill_i18n::Language;
use dropmill_tools::{IMAGE_TO_PDF, Settings, VIDEO_COMPRESS, VIDEO_CONCAT, VIDEO_TO_WEBP};
use gpui_kit::{AppContext as _, component::WindowExt as _, px, size, test::TestWindowExt as _};
use std::{path::PathBuf, sync::Arc, time::Duration};

#[test]
fn screenshots() {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(out) = std::env::var_os("DROPMILL_SCREENSHOTS") else {
        return;
    };
    let dir = PathBuf::from(out);
    std::fs::create_dir_all(&dir).unwrap();
    let d = fixture(5);
    let mixed = mixed_fixture();
    std::fs::copy(
        d.path().join("0.png"),
        d.path()
            .join("long-file-name-中文-0123456789-0123456789-0123456789-0123456789.png"),
    )
    .unwrap();

    for (width, height, lang, appearance, scale) in [
        (1120, 760, Language::En, Appearance::Light, 1.),
        (790, 520, Language::ZhCn, Appearance::Dark, 1.),
        (1440, 900, Language::ZhCn, Appearance::Light, 2.),
    ] {
        let mut cx = gpui_kit::HeadlessAppContext::with_platform(
            Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("DejaVu Sans")),
            Arc::new(gpui_kit::assets::AllAssets),
            gpui_platform::current_headless_renderer,
        );
        cx.update(gpui_kit::init);
        let mut entity = None;
        let wh = cx
            .open_window(size(px(width as f32), px(height as f32)), |w, cx| {
                let app = cx.new(|cx| Mill::new(w, cx));
                entity = Some(app.clone());
                cx.new(|cx| gpui_kit::base::Root::new(app, w, cx))
            })
            .unwrap();
        let view = entity.unwrap();
        cx.simulate_window_scale_factor_change(wh.into(), scale);

        for state in [
            "home",
            "empty",
            "loaded",
            "mixed",
            "collapsed",
            "running",
            "done",
            "error",
            "dialog",
            "video",
            "compress",
            "compress-avi",
            "webp",
            "settings",
        ] {
            cx.update_window(wh.into(), |_, w, cx| {
                view.update(cx, |a, cx| {
                    match state {
                        "home" => {
                            a.preferences.language = lang;
                            a.preferences.appearance = appearance;
                            apply_theme(&a.preferences, w, cx);
                        }
                        "empty" => {
                            a.active().runner.wake = None;
                            a.choose(IMAGE_TO_PDF, cx);
                        }
                        "loaded" => {
                            a.active().launch(Action::Import(vec![d.path().into()]));
                            settle(a.active());
                            a.active().inspector.advanced = true;
                        }
                        "mixed" => {
                            a.active().launch(Action::Import(vec![mixed.path().into()]));
                            settle(a.active());
                            a.active().apply("jpeg-quality", "72");
                            settle(a.active());
                        }
                        "collapsed" => {
                            a.active().inspector.collapsed = true;
                            a.active().inspector.drawer = false;
                        }
                        "running" => {
                            a.active().inspector.collapsed = false;
                            a.active().launch(Action::Run);
                        }
                        "done" => settle(a.active()),
                        "error" => {
                            let p = d.path().join("bad.png");
                            std::fs::write(&p, b"corrupt").unwrap();
                            a.active().launch(Action::Import(vec![p.clone()]));
                            settle(a.active());
                            std::fs::remove_file(p).unwrap();
                        }
                        "dialog" => a.close_tab(a.tab().id, w, cx),
                        "settings" => a.settings_open = true,
                        "compress-avi" => {
                            a.active().apply("format", "avi");
                            a.active().inspector.advanced = true;
                            a.active().inspector.drawer = true;
                        }
                        _ => {
                            w.close_all_dialogs(cx);
                            a.add_tab();
                            a.active().settings = Some(Settings::new(match state {
                                "video" => VIDEO_CONCAT,
                                "webp" => VIDEO_TO_WEBP,
                                _ => VIDEO_COMPRESS,
                            }));
                            a.active().inspector.advanced = true;
                            a.active().inspector.drawer = true;
                        }
                    }
                    cx.notify();
                });
                w.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.advance_clock(Duration::from_millis(250));
            cx.update_window(wh.into(), |_, w, cx| w.render_frame(cx))
                .unwrap();
            cx.update_window(wh.into(), |_, w, cx| {
                if state == "dialog" {
                    assert!(w.has_active_dialog(cx));
                }
                let t = view.read(cx).tab();
                if matches!(state, "loaded" | "error" | "done") {
                    let header = w.find("file-header").bounds();
                    for f in &t.inputs.files {
                        let row = w.find(("row", f.id as usize)).bounds();
                        assert_eq!(row.size.width, header.size.width);
                        assert_eq!(row.origin.x, header.origin.x);
                        assert_eq!(row.size.height, px(38.));
                    }
                }
                if state == "collapsed" {
                    assert!(w.find("toggle").visible());
                } else if matches!(state, "empty" | "loaded") && width >= 940 {
                    assert!(w.try_find("toggle").is_none());
                }
                if state == "error" {
                    assert_eq!(t.report.failed, 1);
                    assert!(!t.can_run());
                }
                if state == "done" {
                    assert_eq!(t.report.status, Some(Status::Success));
                }
                if matches!(state, "empty" | "loaded" | "running" | "done" | "error") {
                    let action = w
                        .find(match state {
                            "running" => "cancel",
                            "done" => "open",
                            _ => "run",
                        })
                        .bounds();
                    assert!(
                        action.right() <= px(width as f32) && action.bottom() <= px(height as f32)
                    );
                }
            })
            .unwrap();
            let image = cx.capture_screenshot(wh.into()).unwrap();
            assert_eq!(
                image.dimensions(),
                (
                    (width as f32 * scale) as u32,
                    (height as f32 * scale) as u32
                )
            );
            assert!(image.pixels().any(|p| *p != image[(0, 0)]));
            image
                .save(dir.join(format!("{width}-{state}.png")))
                .unwrap();
        }
    }
}
