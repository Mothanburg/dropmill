use crate::{
    app::Mill,
    state::{Action, Filter},
    theme::accent,
    ui::{format_bytes, format_clock, icon},
};
use dropmill_core::{Phase, Status};
use dropmill_i18n::{t, tr};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    progress::Progress,
    v_flex,
};
use gpui_kit::{Context, Div, ParentElement as _, Styled as _, div, px};

impl Mill {
    pub fn render_footer(&self, cx: &mut Context<Self>) -> Div {
        let tab = self.tab();
        let report = &tab.report;
        let tool = tab.tool().unwrap();
        let count = tab.inputs.files.len();

        let mut row = h_flex()
            .flex_none()
            .w_full()
            .h(px(64.))
            .border_t_1()
            .border_color(cx.theme().border)
            .px_4()
            .gap_3();

        let info = if tab.busy() && tab.runner.phase == Phase::Scanning {
            Phase::Scanning.label()
        } else if tab.busy() {
            format!(
                "{}    {} / {}    {}s",
                tab.runner.phase.label(),
                if tab.runner.phase == Phase::Probing {
                    report.read
                } else {
                    report.progress as usize
                },
                count,
                tab.elapsed()
            )
        } else if count == 0 {
            tr("footer.waiting_files")
        } else if let Some(out) = &report.artifact
            && let Some(path) = &out.output
        {
            format!(
                "{}    {}    {}s",
                path.file_name().unwrap().to_string_lossy(),
                format_bytes(out.bytes),
                tab.elapsed()
            )
        } else if report.status == Some(Status::Cancelled) {
            tr("footer.cancelled")
        } else if tool.map() && report.status.is_some() {
            format!(
                "{} {}    {} {}    {}{}",
                report.ok,
                tr("footer.done_short"),
                report.failed,
                tr("footer.failed_short"),
                if report.delta > 0 {
                    "+"
                } else if report.delta < 0 {
                    "−"
                } else {
                    ""
                },
                format_bytes(report.delta.unsigned_abs() as u64)
            )
        } else {
            let mut parts = vec![
                t!("footer.files_count", count = count),
                format_bytes(report.bytes),
            ];
            if report.duration > 0. {
                parts.push(format_clock(report.duration));
            }
            if let Some(plan) = &tab.plan {
                let summary = &plan.summary;
                if let (Some(w), Some(h)) = (summary.canvas_width, summary.canvas_height) {
                    parts.push(format!("{w}×{h}"));
                }
                if summary.padded > 0 {
                    parts.push(t!("footer.summary_padded", count = summary.padded));
                }
                if summary.silent > 0 {
                    parts.push(t!("footer.summary_silent", count = summary.silent));
                }
                if let Some(frames) = summary.estimated_frames
                    && frames > 0
                {
                    parts.push(t!("footer.summary_frames", count = frames));
                }
            }
            parts.join("  ·  ")
        };

        let mut summary = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(div().truncate().child(info));
        if tab.busy() {
            let progress = tab.fraction();
            summary = summary.child(
                Progress::new("progress")
                    .loading(progress.is_none())
                    .value((progress.unwrap_or(0.) * 100.) as f32)
                    .color(accent(cx)),
            );
        }
        row = row.child(summary);

        if tab.busy() {
            return row.child(
                Button::new("cancel")
                    .label(tr("footer.cancel_task"))
                    .on_click(cx.listener(|app, _, _, _| app.tab().cancel())),
            );
        }
        if !report.message.is_empty() {
            let msg = report.message.clone();
            row = row.child(
                Button::new("details")
                    .small()
                    .label(tr("footer.error_details"))
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.details(msg.clone(), window, cx);
                    })),
            );
        }
        if report.failed + report.warnings > 0 && !(tool.map() && report.status.is_some()) {
            let (badge_label, filter) = if report.failed > 0 {
                (
                    t!("footer.failed_count", count = report.failed),
                    Filter::Failed,
                )
            } else {
                (
                    t!("footer.warnings_count", count = report.warnings),
                    Filter::Warning,
                )
            };
            row = row.child(
                Button::new("problems")
                    .small()
                    .ghost()
                    .icon(icon("triangle-alert"))
                    .label(badge_label)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.active().filter(filter);
                        cx.notify();
                    })),
            );
        }
        if let Some(path) = report.artifact.as_ref().and_then(|r| r.output.clone()) {
            let open_path = path.clone();
            return row
                .child(
                    Button::new("locate")
                        .label(tr("footer.reveal_file"))
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
                .child(
                    Button::new("open")
                        .primary()
                        .label(tr("footer.open_result"))
                        .on_click(move |_, _, _| {
                            let _ = open::that_detached(&open_path);
                        }),
                );
        }
        if tool.map() && report.status.is_some() {
            if report.ok > 0 {
                row = row.child(Button::new("results").label(tr("footer.results")).on_click(
                    cx.listener(|app, _, _, cx| {
                        app.active().filter(Filter::Success);
                        cx.notify();
                    }),
                ));
            }
            if report.failed > 0 {
                return row.child(
                    Button::new("retry")
                        .primary()
                        .label(tr("footer.retry_failed"))
                        .disabled(!tab.inspector.valid())
                        .on_click(cx.listener(|app, _, _, cx| {
                            let ids = (0..app.tab().report.rows.len())
                                .filter(|&i| app.tab().state(i) == Filter::Failed)
                                .collect();
                            app.active().launch(Action::Retry(ids));
                            cx.notify();
                        })),
                );
            }
            if report.status == Some(Status::Success) {
                return row;
            }
        }
        row.child(
            Button::new("run")
                .primary()
                .icon(icon("play"))
                .label(tool.0.action())
                .disabled(!tab.can_run())
                .on_click(cx.listener(|app, _, _, cx| {
                    app.active().launch(Action::Run);
                    cx.notify();
                })),
        )
    }
}
