use super::{LOCALE_LOCK, fixture, settle};
use crate::{app::Mill, state::Action};
use dropmill_tools::{IMAGE_TO_PDF, VIDEO_COMPRESS};
use gpui_kit::{AppContext as _, component::WindowExt as _, test::TestWindowExt as _};

#[gpui_kit::test]
async fn navigation(cx: &mut gpui_kit::TestAppContext) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
            cx.notify();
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
    });
}

#[gpui_kit::test]
async fn inline_edit_and_safe_dialog(cx: &mut gpui_kit::TestAppContext) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        // No input -> path input & placeholder must be blank (never "Auto").
        assert_eq!(input.read(cx).value().as_ref(), "");
        assert_eq!(view.read(cx).tab().inspector.placeholders["path"], "");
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
    });
}

#[gpui_kit::test]
async fn import_feedback_and_one_summary_per_batch(cx: &mut gpui_kit::TestAppContext) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        w.press("ctrl-t", cx);
        w.render_frame(cx);
        assert!(w.find("image-to-pdf").visible());
        w.click("image-to-pdf", cx);
        w.render_frame(cx);
        view.update(cx, |a, cx| {
            a.active().runner.wake = None;
            a.active().launch(Action::Import(paths));
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.find("cancel").visible());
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
