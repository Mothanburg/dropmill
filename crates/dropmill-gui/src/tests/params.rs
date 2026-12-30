use super::{LOCALE_LOCK, fixture, mixed_fixture, settle};
use crate::{app::Mill, state::Action, theme::apply_theme};
use dropmill_i18n::Language;
use dropmill_tools::{IMAGE_TO_PDF, Quality, VIDEO_COMPRESS, VIDEO_TO_WEBP};
use gpui_kit::{AppContext as _, point, px, test::TestWindowExt as _};

#[gpui_kit::test]
async fn slider_drag_updates_live_and_commits_without_snapback(cx: &mut gpui_kit::TestAppContext) {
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
        view.update(cx, |app, cx| {
            app.preferences.language = Language::En;
            apply_theme(&app.preferences, w, cx);
            app.choose(IMAGE_TO_PDF, cx);
            app.active().inspector.advanced = true;
            cx.notify();
        });
        w.render_frame(cx);

        // Initial JPEG quality follows Balanced preset (75), slider synced to 75.
        let slider = view.read(cx).tab().inspector.sliders["jpeg-quality"].clone();
        assert_eq!(slider.read(cx).value().start().round() as u32, 75);
        let _input = view.read(cx).tab().inspector.inputs["jpeg-quality"].clone();
        assert_eq!(
            view.read(cx).tab().inspector.placeholders["jpeg-quality"],
            "75"
        );

        // Click High preset -> slider & placeholder immediately jump to 88 without inputs.
        w.click("high", cx);
        w.render_frame(cx);
        assert_eq!(slider.read(cx).value().start().round() as u32, 88);
        assert_eq!(
            view.read(cx).tab().inspector.placeholders["jpeg-quality"],
            "88"
        );

        // Drag slider continuously from 50% to 35% of track width using TestWindowExt::drag.
        let bounds = w.find("slider-bar-container").bounds();
        let start = point(bounds.left() + bounds.size.width * 0.5, bounds.center().y);
        let target = point(bounds.left() + bounds.size.width * 0.35, bounds.center().y);
        w.drag(start, target, cx);
        w.render_frame(cx);
    });
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        w.render_frame(cx);
        let slider = view.read(cx).tab().inspector.sliders["jpeg-quality"].clone();
        let input = view.read(cx).tab().inspector.inputs["jpeg-quality"].clone();

        // Committed value stays persisted (~35) and custom quality badge appears.
        let committed: u32 = view
            .read(cx)
            .tab()
            .settings
            .as_ref()
            .unwrap()
            .value("jpeg-quality")
            .parse()
            .expect("jpeg-quality must be committed as integer");
        assert!(
            (25..=45).contains(&committed),
            "committed slider value unexpected: {committed}"
        );
        assert_eq!(slider.read(cx).value().start().round() as u32, committed);
        assert_eq!(input.read(cx).value().as_ref(), committed.to_string());
        assert!(
            view.read(cx)
                .tab()
                .settings
                .as_ref()
                .unwrap()
                .effective_quality_preset(None)
                .is_none()
        );
        assert!(w.find("quality-custom-badge").visible());

        // Clicking Small preset clears override and snaps slider & placeholder to 60.
        w.click("small", cx);
        w.render_frame(cx);
        assert_eq!(
            view.read(cx)
                .tab()
                .settings
                .as_ref()
                .unwrap()
                .value("jpeg-quality"),
            "auto"
        );
        assert_eq!(slider.read(cx).value().start().round() as u32, 60);
        assert_eq!(input.read(cx).value().as_ref(), "");
        assert_eq!(
            view.read(cx).tab().inspector.placeholders["jpeg-quality"],
            "60"
        );
    });
}

#[gpui_kit::test]
async fn parameter_four_state_lifecycle_and_step_from_inferred(cx: &mut gpui_kit::TestAppContext) {
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let single_dir = fixture(3);
    let mixed_dir = mixed_fixture();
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
            cx.notify();
        });
        w.render_frame(cx);

        // State 1 (No inputs): path is blank, page width shows "Auto".
        let path_input = view.read(cx).tab().inspector.inputs["path"].clone();
        let size_input = view.read(cx).tab().inspector.inputs["size"].clone();
        assert_eq!(view.read(cx).tab().inspector.placeholders["path"], "");
        assert_eq!(view.read(cx).tab().inspector.placeholders["size"], "Auto");

        // State 2 (Single-orientation inputs added): path & width infer muted values in place.
        view.update(cx, |app, cx| {
            app.active()
                .launch(Action::Import(vec![single_dir.path().into()]));
            settle(app.active());
            cx.notify();
        });
        w.render_frame(cx);
        assert_eq!(path_input.read(cx).value().as_ref(), "");
        assert!(view.read(cx).tab().inspector.placeholders["path"].ends_with(".pdf"));
        assert_eq!(size_input.read(cx).value().as_ref(), "");
        assert_eq!(view.read(cx).tab().inspector.placeholders["size"], "32");

        // State 3 (Inputs updated -> mixed portrait & landscape): auto placeholder updates live!
        view.update(cx, |app, cx| {
            app.active()
                .launch(Action::Import(vec![mixed_dir.path().into()]));
            settle(app.active());
            cx.notify();
        });
        w.render_frame(cx);
        assert_eq!(
            view.read(cx).tab().inspector.placeholders["size"],
            "P32/L1600"
        );

        // State 4 (Step decrement from inferred value -> starts from 1600, NOT 0!).
        let size_bounds = w.find("inspector-content").bounds();
        assert!(size_bounds.size.width >= px(280.));
        size_input.update(cx, |_, cx| {
            cx.emit(gpui_kit::component::input::NumberInputEvent::Step(
                gpui_kit::component::input::StepAction::Decrement,
            ));
        });
    });
    vcx.run_until_parked();
    vcx.update(|w, cx| {
        let size_input = view.read(cx).tab().inspector.inputs["size"].clone();
        w.render_frame(cx);
        view.update(cx, |app, _| settle(app.active()));
        w.render_frame(cx);
        assert_eq!(size_input.read(cx).value().as_ref(), "1598");
        assert_eq!(
            view.read(cx).tab().settings.as_ref().unwrap().value("size"),
            "1598"
        );

        // Removing an input keeps the manually locked width fixed at 1598!
        view.update(cx, |app, cx| {
            let first_id = app.tab().inputs.files[0].id;
            app.active().remove(Some(first_id));
            settle(app.active());
            cx.notify();
        });
        w.render_frame(cx);
        assert_eq!(size_input.read(cx).value().as_ref(), "1598");

        // Clearing the input reverts cleanly to "auto" with zero errors!
        view.update(cx, |app, cx| {
            app.active().apply("size", "");
            settle(app.active());
            cx.notify();
        });
        w.render_frame(cx);
        assert!(view.read(cx).tab().inspector.errors.is_empty());
        assert_eq!(
            view.read(cx).tab().settings.as_ref().unwrap().value("size"),
            "auto"
        );
        assert_eq!(size_input.read(cx).value().as_ref(), "");
    });
}

#[gpui_kit::test]
async fn video_tools_sync_presets_and_folder_mode_has_no_premature_error(
    cx: &mut gpui_kit::TestAppContext,
) {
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
        view.update(cx, |app, cx| {
            app.preferences.language = Language::En;
            apply_theme(&app.preferences, w, cx);
            app.choose(VIDEO_COMPRESS, cx);
            app.active().inspector.advanced = true;
            cx.notify();
        });
        w.render_frame(cx);

        // Switching to Folder mode must NOT produce a red validation error immediately.
        view.update(cx, |app, cx| {
            app.active().set_output_mode(true);
            cx.notify();
        });
        w.render_frame(cx);
        assert!(view.read(cx).tab().inspector.errors.is_empty());
        assert!(!view.read(cx).tab().inspector.valid());

        // Baseline CRF for H.265 @ 720p tracks Balanced (26) -> High (22) -> Small (30).
        let crf_slider = view.read(cx).tab().inspector.sliders["crf"].clone();
        assert_eq!(crf_slider.read(cx).value().start().round() as u32, 26);
        w.click("high", cx);
        w.render_frame(cx);
        assert_eq!(crf_slider.read(cx).value().start().round() as u32, 22);
        assert_eq!(
            view.read(cx)
                .tab()
                .settings
                .as_ref()
                .unwrap()
                .effective_quality_preset(None),
            Some(Quality::High)
        );

        // WebP static caps & quality linkage.
        view.update(cx, |app, cx| {
            app.add_tab();
            app.choose(VIDEO_TO_WEBP, cx);
            app.active().inspector.advanced = true;
            cx.notify();
        });
        w.render_frame(cx);
        let webp_slider = view.read(cx).tab().inspector.sliders["webp-quality"].clone();
        assert_eq!(webp_slider.read(cx).value().start().round() as u32, 60);
        w.click("small", cx);
        w.render_frame(cx);
        assert_eq!(webp_slider.read(cx).value().start().round() as u32, 45);
    });
}
