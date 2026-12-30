use super::*;
use dropmill_tools::{IMAGE_TO_PDF, VIDEO_COMPRESS};
#[cfg(target_os = "linux")]
use dropmill_tools::{VIDEO_CONCAT, VIDEO_TO_WEBP};
use gpui_kit::test::TestWindowExt;
fn settle(t: &mut Tab) {
    let start = std::time::Instant::now();
    while t.busy() {
        t.poll();
        assert!(start.elapsed().as_secs() < 30, "worker timed out");
        std::thread::sleep(Duration::from_millis(3))
    }
}
fn fixture(count: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("0.png");
    image::RgbImage::new(32, 48).save(&first).unwrap();
    for i in 1..count {
        std::fs::copy(&first, dir.path().join(format!("{i}.png"))).unwrap();
    }
    dir
}
#[gpui_kit::test]
async fn navigation(cx: &mut gpui_kit::TestAppContext) {
    cx.update(gpui_kit::init);
    let mut view = None;
    let (_, vcx) = cx.add_window_view(|w, cx| {
        let app = cx.new(|cx| Mill::new(w, cx));
        view = Some(app.clone());
        gpui_kit::base::Root::new(app, w, cx)
    });
    let view = view.unwrap();
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
        w.press("down", cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).tab().tool(), Some(IMAGE_TO_PDF));
        view.update(cx, |a, cx| {
            a.active().recursive = true;
            cx.notify()
        });
        w.render_frame(cx);
        w.press("ctrl-t", cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).tab().tool(), Some(VIDEO_COMPRESS));
        assert!(!view.read(cx).tab().recursive);
        w.render_frame(cx);
        w.press("ctrl-tab", cx);
        assert!(view.read(cx).tab().recursive);
        w.press("ctrl-w", cx);
        w.press("ctrl-w", cx);
        assert_eq!(view.read(cx).tabs.len(), 1);
        assert!(view.read(cx).tab().tool().is_none());
    })
}
#[test]
fn stable_selection_filters_and_changes() {
    let d = fixture(5);
    let mut t = Tab::new(1);
    t.settings = Some(Settings::new(IMAGE_TO_PDF));
    t.launch(Action::Import(vec![d.path().into()]));
    settle(&mut t);
    let first = t.inputs.files[0].id;
    t.select(0, false, false);
    t.select(2, true, false);
    assert_eq!(t.table.selected.len(), 3);
    t.reorder(first, t.inputs.files[2].id);
    settle(&mut t);
    assert_eq!(t.inputs.files[2].id, first);
    t.filter(Filter::Failed);
    t.select_all();
    t.remove(None);
    assert_eq!(t.inputs.files.len(), 5);
    t.reorder(first, t.inputs.files[0].id);
    assert_eq!(t.inputs.files[2].id, first);
    t.filter(Filter::All);
    t.inputs.sort(Sort::Listed);
    assert_eq!(t.inputs.files[0].id, first);
    std::fs::write(d.path().join("0.png"), b"bad").unwrap();
    t.launch(Action::Update);
    t.apply("size", "512");
    settle(&mut t);
    assert_eq!(t.plan.as_ref().unwrap().items[1].width, 512);
    assert!(!t.can_run());
    t.filter(Filter::Failed);
    t.select_all();
    t.remove(None);
    settle(&mut t);
    assert_eq!(t.inputs.files.len(), 4);
    t.filter(Filter::All);
    t.launch(Action::Run);
    settle(&mut t);
    assert_eq!(t.report.status, Some(Status::Success));
    assert!(t.report.artifact.unwrap().output.unwrap().exists());
    assert!(t.report.rows.iter().all(|r| r.result.is_none()));
}
#[gpui_kit::test]
async fn virtual_list_two_batches_and_parallel_tabs(cx: &mut gpui_kit::TestAppContext) {
    let d = fixture(1000);
    let extra = fixture(1);
    cx.update(gpui_kit::init);
    let mut view = None;
    let (_, vcx) = cx.add_window_view(|w, cx| {
        let app = cx.new(|cx| Mill::new(w, cx));
        view = Some(app.clone());
        gpui_kit::base::Root::new(app, w, cx)
    });
    let view = view.unwrap();
    vcx.update(|w, cx| {
        view.update(cx, |a, cx| {
            // The deterministic GPUI scheduler cannot be woken by an OS thread.
            // Drive the real worker receiver explicitly through settle().
            a.active().runner.wake = None;
            a.choose(IMAGE_TO_PDF, cx);
            a.active().launch(Action::Import(vec![d.path().into()]));
            a.active().launch(Action::Import(vec![extra.path().into()]));
            settle(a.active());
            assert_eq!(a.tab().plan.as_ref().unwrap().items.len(), 1001);
            cx.notify();
        });
        w.render_frame(cx);
        let files = &view.read(cx).tab().inputs.files;
        let first = ("row", files[0].id as usize);
        let second = ("row", files[1].id as usize);
        let bounds = w.find(first).bounds();
        assert_eq!(bounds.size.height, px(38.));
        assert_eq!(bounds.size.width, w.find("file-header").bounds().size.width);
        assert_eq!(bounds.size.width, w.find(second).bounds().size.width);
        w.click(first, cx);
        w.press("shift-down", cx);
        assert_eq!(view.read(cx).tab().table.selected.len(), 2);
        w.drag_to(first, second, cx);
        view.update(cx, |a, cx| {
            settle(a.active());
            assert_eq!(a.tab().inputs.files[0].id as usize, second.1);
            cx.notify()
        });
        w.render_frame(cx);
        w.press("f5", cx);
        w.press("ctrl-t", cx);
        view.update(cx, |a, cx| {
            assert!(a.tabs[0].running());
            // The deterministic GPUI scheduler cannot be woken by an OS thread.
            // Drive the real worker receiver explicitly through settle().
            a.active().runner.wake = None;
            a.choose(IMAGE_TO_PDF, cx);
            a.active()
                .launch(Action::Import(vec![d.path().join("0.png")]));
            settle(a.active());
            a.active().launch(Action::Run);
            settle(a.active());
            settle(&mut a.tabs[0]);
            for t in &a.tabs {
                assert_eq!(
                    t.report.status,
                    Some(Status::Success),
                    "{}",
                    t.report.message
                )
            }
            assert_ne!(
                a.tabs[0].report.artifact.as_ref().unwrap().output,
                a.tabs[1].report.artifact.as_ref().unwrap().output
            );
            cx.notify()
        });
        w.render_frame(cx);
        w.press("ctrl-tab", cx);
        w.render_frame(cx);
        assert_eq!(view.read(cx).tab().report.rows.len(), 1001);
    })
}
#[cfg(target_os = "linux")]
#[test]
fn screenshots() {
    let Some(out) = std::env::var_os("DROPMILL_SCREENSHOTS") else {
        return;
    };
    let dir = PathBuf::from(out);
    std::fs::create_dir_all(&dir).unwrap();
    let d = fixture(5);
    std::fs::copy(
        d.path().join("0.png"),
        d.path()
            .join("long-file-name-中文-0123456789-0123456789-0123456789-0123456789.png"),
    )
    .unwrap();
    for (width, height, zh, dark, scale) in [
        (1120, 760, false, false, 1.),
        (790, 520, true, true, 1.),
        (1440, 900, true, false, 2.),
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
            "home", "empty", "loaded", "running", "done", "error", "dialog", "video", "compress",
            "webp", "settings",
        ] {
            cx.update_window(wh.into(), |_, w, cx| {
                view.update(cx, |a, cx| {
                    match state {
                        "home" => {
                            a.preferences.language = if zh { 1 } else { 2 };
                            a.preferences.appearance = if dark { 2 } else { 1 };
                            a.preferences.theme(w, cx)
                        }
                        "empty" => {
                            a.active().runner.wake = None;
                            a.choose(IMAGE_TO_PDF, cx)
                        }
                        "loaded" => {
                            a.active().launch(Action::Import(vec![d.path().into()]));
                            settle(a.active());
                        }
                        "running" => a.active().launch(Action::Run),
                        "done" => settle(a.active()),
                        "error" => {
                            let p = d.path().join("bad.png");
                            std::fs::write(&p, b"corrupt").unwrap();
                            a.active().launch(Action::Import(vec![p.clone()]));
                            settle(a.active());
                            std::fs::remove_file(p).unwrap();
                        }
                        "dialog" => a.close(a.tab().id, w, cx),
                        "settings" => a.settings_open = true,
                        _ => {
                            w.close_all_dialogs(cx);
                            a.add();
                            a.active().settings = Some(Settings::new(match state {
                                "video" => VIDEO_CONCAT,
                                "webp" => VIDEO_TO_WEBP,
                                _ => VIDEO_COMPRESS,
                            }));
                            a.active().inspector.advanced = true;
                            a.active().inspector.drawer = true;
                        }
                    }
                    cx.notify()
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
                    assert!(w.has_active_dialog(cx))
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
                if state == "error" {
                    assert_eq!(t.report.failed, 1);
                    assert!(!t.can_run())
                }
                if state == "done" {
                    assert_eq!(t.report.status, Some(Status::Success))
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
                .unwrap()
        }
    }
}

#[gpui_kit::test]
async fn inline_edit_and_safe_dialog(cx: &mut gpui_kit::TestAppContext) {
    cx.update(gpui_kit::init);
    let mut view = None;
    let (_, vcx) = cx.add_window_view(|w, cx| {
        let app = cx.new(|cx| Mill::new(w, cx));
        view = Some(app.clone());
        gpui_kit::base::Root::new(app, w, cx)
    });
    let view = view.unwrap();
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
        w.click("image-to-pdf", cx);
    });
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
        let input = view.read(cx).tab().inspector.inputs["path"].clone();
        input.update(cx, |s, cx| s.focus(w, cx));
        w.render_frame(cx);
        w.input("我的文档", cx);
        assert_eq!(input.read(cx).value().as_ref(), "我的文档");
    });
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.press("enter", cx);
    });
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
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
        assert!(view.read(cx).tab().target().ends_with("我的文档.pdf"));
        w.press("ctrl-w", cx);
        w.render_frame(cx);
        assert!(w.has_active_dialog(cx));
        w.press("escape", cx);
        w.render_frame(cx);
        assert!(!w.has_active_dialog(cx));
        assert_eq!(view.read(cx).tab().tool(), Some(IMAGE_TO_PDF));
    })
}
#[test]
fn large_batch_and_no_hidden_deletion() {
    let d = fixture(10000);
    let mut t = Tab::new(1);
    t.settings = Some(Settings::new(IMAGE_TO_PDF));
    let start = std::time::Instant::now();
    t.launch(Action::Import(vec![d.path().into()]));
    assert!(t.busy());
    eprintln!("First feedback after {:?}", start.elapsed());
    settle(&mut t);
    assert_eq!(t.table.visible.len(), 10000);
    t.select(0, false, false);
    t.select(9999, true, false);
    assert_eq!(t.table.selected.len(), 10000);
    t.filter(Filter::Warning);
    t.select_all();
    t.remove(None);
    t.filter(Filter::All);
    assert_eq!(t.table.visible.len(), 10000);
    let last = t.inputs.files[9999].id;
    t.reorder(last, t.inputs.files[0].id);
    settle(&mut t);
    assert_eq!(t.sources[0].input.id, last);
    assert_eq!(t.plan.as_ref().unwrap().items[0].source.input.id, last);
}

#[gpui_kit::test]
async fn import_feedback_and_one_summary_per_batch(cx: &mut gpui_kit::TestAppContext) {
    let d = fixture(500);
    let mut paths = (0..500)
        .map(|i| d.path().join(format!("{i}.png")))
        .collect::<Vec<_>>();
    let bad = d.path().join("unsupported.bin");
    std::fs::write(&bad, b"unsupported").unwrap();
    paths.push(paths[0].clone());
    paths.push(bad);
    cx.update(gpui_kit::init);
    let mut view = None;
    let (_, vcx) = cx.add_window_view(|w, cx| {
        let app = cx.new(|cx| Mill::new(w, cx));
        view = Some(app.clone());
        gpui_kit::base::Root::new(app, w, cx)
    });
    let view = view.unwrap();
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
        let begin = std::time::Instant::now();
        w.press("ctrl-t", cx);
        w.render_frame(cx);
        assert!(w.find("image-to-pdf").visible());
        eprintln!("New task to catalog frame {:?}", begin.elapsed());
        w.click("image-to-pdf", cx);
        w.render_frame(cx);
        let begin = std::time::Instant::now();
        view.update(cx, |a, cx| {
            a.active().runner.wake = None;
            a.active().launch(Action::Import(paths));
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.find("cancel").visible());
        eprintln!("Import to feedback frame {:?}", begin.elapsed());
        view.update(cx, |a, cx| {
            settle(a.active());
            assert_eq!(a.tab().inputs.files.len(), 500);
            assert_eq!(a.tab().notices.len(), 1);
            assert_eq!(a.tab().notices[0].1.len(), 2);
            a.import_dialog(w, cx);
            assert!(a.tab().notices.is_empty());
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.has_active_dialog(cx));
        w.click("expand", cx);
        w.render_frame(cx);
        w.click("ok", cx);
        w.render_frame(cx);
        assert!(!w.has_active_dialog(cx));
        view.update(cx, |a, cx| a.import_dialog(w, cx));
        assert!(!w.has_active_dialog(cx));
    });
}
