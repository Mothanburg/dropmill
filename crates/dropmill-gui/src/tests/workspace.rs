use super::{LOCALE_LOCK, fixture, settle};
use crate::{
    app::Mill,
    state::{Action, Filter, Tab},
    theme::apply_theme,
};
use dropmill_core::{Sort, Status};
use dropmill_i18n::Language;
use dropmill_tools::{IMAGE_TO_PDF, Settings};
use gpui_kit::{AppContext as _, px, test::TestWindowExt as _};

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

#[test]
fn large_batch_and_no_hidden_deletion() {
    let d = fixture(10000);
    let mut t = Tab::new(1);
    t.settings = Some(Settings::new(IMAGE_TO_PDF));
    t.launch(Action::Import(vec![d.path().into()]));
    assert!(t.busy());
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
async fn layout_alignment_inspector_toggle_tooltip_and_i18n_switch(
    cx: &mut gpui_kit::TestAppContext,
) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = fixture(2);
    let bad = d.path().join("corrupt.png");
    std::fs::write(&bad, b"not an image").unwrap();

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
        view.update(cx, |app, cx| {
            app.preferences.language = Language::En;
            apply_theme(&app.preferences, w, cx);
            app.active().runner.wake = None;
            app.choose(IMAGE_TO_PDF, cx);
            app.active().launch(Action::Import(vec![d.path().into()]));
            settle(app.active());
            cx.notify();
        });
        w.render_frame(cx);

        // 1. Advanced settings disclosure must be left-aligned with inspector content padding!
        let inspector_bounds = w.find("inspector-content").bounds();
        let adv_bounds = w.find("advanced").bounds();
        let pad_left = inspector_bounds.origin.x + px(16.);
        assert!(
            (adv_bounds.origin.x - pad_left).abs() <= px(2.),
            "advanced button is not left-aligned: adv.x={:?}, expected ~{:?}",
            adv_bounds.origin.x,
            pad_left
        );

        // 2. Inspector toggle button MUST be hidden while inspector is expanded!
        assert!(w.try_find("toggle").is_none());
        assert!(w.find("collapse").visible());

        // Collapse inspector -> toggle button appears!
        w.click("collapse", cx);
        w.render_frame(cx);
        assert!(w.find("toggle").visible());
        assert!(w.try_find("collapse").is_none());

        // Re-expand via toggle -> toggle disappears again!
        w.click("toggle", cx);
        w.render_frame(cx);
        assert!(w.try_find("toggle").is_none());
        assert!(w.find("collapse").visible());

        // 3. Failed-row tooltip must NEVER show "0×0".
        let bad_index = view
            .read(cx)
            .tab()
            .inputs
            .files
            .iter()
            .position(|f| f.path.ends_with("corrupt.png"))
            .unwrap();
        let tip = view.read(cx).row_tooltip(bad_index);
        assert!(!tip.contains("0×0"), "failed tooltip leaked 0×0: {tip}");
        assert!(
            tip.contains("Error:"),
            "failed tooltip missing Error label: {tip}"
        );

        // 4. Switching language live updates tooltips & placeholders cleanly.
        view.update(cx, |app, cx| {
            app.preferences.language = Language::ZhCn;
            apply_theme(&app.preferences, w, cx);
            for tab in &mut app.tabs {
                tab.inspector.refresh_language();
            }
            cx.notify();
        });
        w.render_frame(cx);
        let zh_tip = view.read(cx).row_tooltip(bad_index);
        assert!(
            zh_tip.contains("错误:"),
            "zh tooltip did not switch: {zh_tip}"
        );

        // 5. Dragging the inspector resize handle smoothly adjusts panel width, double-click resets.
        let before_width = view.read(cx).width;
        let handle = w.find("resize").bounds();
        let from = handle.center();
        let to = gpui_kit::point(from.x - px(60.), from.y);
        w.drag(from, to, cx);
        w.render_frame(cx);
        let resized_width = view.read(cx).width;
        assert!(
            resized_width > before_width + 20. && resized_width <= 480.,
            "resize handle did not widen inspector: before={before_width}, after={resized_width}"
        );
        w.double_click("resize", cx);
        w.render_frame(cx);
        assert!((view.read(cx).width - 320.).abs() < 1.);
    });
}

#[gpui_kit::test]
async fn virtual_list_two_batches_and_parallel_tabs(cx: &mut gpui_kit::TestAppContext) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
            cx.notify();
        });
        w.render_frame(cx);
        w.press("f5", cx);
        w.press("ctrl-t", cx);
        view.update(cx, |a, cx| {
            assert!(a.tabs[0].running());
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
                );
            }
            assert_ne!(
                a.tabs[0].report.artifact.as_ref().unwrap().output,
                a.tabs[1].report.artifact.as_ref().unwrap().output
            );
            cx.notify();
        });
        w.render_frame(cx);
        w.press("ctrl-tab", cx);
        w.render_frame(cx);
        assert_eq!(view.read(cx).tab().report.rows.len(), 1001);
    });
}
