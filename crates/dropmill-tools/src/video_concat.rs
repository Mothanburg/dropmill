use super::*;
use anyhow::Context;
use dropmill_i18n::{t, tr};
use dropmill_media::run;
use std::fs;
use video::*;

impl ExecutionPlan {
    pub(super) fn merge(
        &self,
        v: &VideoOptions,
        encoder: &str,
        task: &Task,
        work: &Path,
        path: &Path,
    ) -> Result<()> {
        let mut manifest = String::new();
        for (i, item) in self.items.iter().enumerate() {
            let name = format!("part{i:08}.mkv");
            self.transcode(v, encoder, true, i, task, &work.join(&name))
                .inspect_err(|_| task.phase(Some(i), Phase::Failed))
                .with_context(|| item.source.input.path.display().to_string())?;
            manifest.push_str(&format!("file {name}\n"));
            task.emit(Event::Progress(i, 1.));
        }
        let list = work.join("list.txt");
        fs::write(&list, manifest)?;
        {
            let _permit = dropmill_core::VIDEO.acquire(task, None)?;
            task.phase(None, Phase::Joining);
            let mut cmd = self.media.ffmpeg();
            cmd.args(["-f", "concat", "-safe", "1", "-i"])
                .arg(list)
                .args(["-c:v", "copy"]);
            if v.audio {
                cmd.args(["-c:a", v.format.audio_encoder(), "-b:a", "192k"]);
            } else {
                cmd.arg("-an");
            }
            v.format.mux(&mut cmd, v.codec);
            cmd.arg(path);
            run(cmd, task, None, None).with_context(|| tr("errors.concat_failed"))?;
        }
        task.phase(None, Phase::Verifying);
        let m = self.media.probe(path, task, None)?;
        let first = &self.items[0];
        ensure!(
            (m.width, m.height) == (first.width, first.height)
                && m.audio == v.audio
                && m.codec == v.codec.stream
                && (!v.audio || m.audio_codec.as_deref() == Some(v.format.audio)),
            "{}",
            tr("errors.concat_mismatch")
        );
        let expected: Option<f64> = self
            .items
            .iter()
            .map(|i| i.source.info.as_ref()?.seconds)
            .sum();
        if let (Some(a), Some(b)) = (expected, m.seconds) {
            let tolerance = (self.items.len() as f64 * (0.12 + 1. / first.fps.unwrap())).max(0.5);
            ensure!(
                (a - b).abs() <= tolerance,
                "{}",
                t!(
                    "errors.duration_mismatch",
                    expected = format!("{a:.2}"),
                    actual = format!("{b:.2}")
                )
            );
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Concat {
    video: VideoOptions,
    horizontal: Option<bool>,
    size: Size,
    rate: Rate,
}

impl Recipe for Concat {
    fn plan(&self, p: &mut ExecutionPlan, t: &Task) -> Result<()> {
        self.video.prepare(p, t)?;
        let info: Vec<_> = p
            .items
            .iter()
            .filter_map(|i| i.source.info.as_ref())
            .collect();
        let use_time = info.iter().all(|m| m.seconds.is_some());
        let weight = |h: bool| {
            info.iter()
                .filter(|m| m.horizontal() == h)
                .map(|m| if use_time { m.seconds.unwrap() } else { 1. })
                .sum::<f64>()
        };
        let horizontal = self
            .horizontal
            .unwrap_or_else(|| weight(true) >= weight(false));
        let side = median(
            info.iter()
                .filter(|v| v.horizontal() == horizontal)
                .map(|m| m.short())
                .collect(),
        )
        .or_else(|| median(info.iter().map(|v| v.short()).collect()))
        .unwrap_or(720);
        let short = even(match self.size {
            Size::Auto => side.min(1080),
            Size::Original => side,
            Size::Pixels(n) => n,
        });
        let long = even((short as f64 * 16. / 9.).round() as u32 + 1);
        let fps = match self.rate {
            Rate::Fps(f) => f,
            _ => info
                .iter()
                .filter_map(|m| m.fps)
                .reduce(f64::max)
                .unwrap_or(30.)
                .min(60.),
        };
        let (w, h) = if horizontal {
            (long, short)
        } else {
            (short, long)
        };
        let (mut pad, mut silence) = (0, 0);
        for item in &mut p.items {
            item.width = w;
            item.height = h;
            item.fps = Some(fps);
            self.video.configure(item, &p.encoder);
            if let Some(m) = &item.source.info {
                if u64::from(m.width) * u64::from(h) != u64::from(m.height) * u64::from(w) {
                    pad += 1;
                    item.warning.get_or_insert("padding".into());
                }
                if !m.audio && self.video.audio {
                    silence += 1;
                    item.warning.get_or_insert("silence".into());
                }
            }
        }
        p.summary.canvas_width = Some(w);
        p.summary.canvas_height = Some(h);
        p.summary.canvas_fps = Some(fps);
        p.summary.padded = pad;
        p.summary.silent = silence;
        p.summary.concat_horizontal = Some(horizontal);
        Ok(())
    }

    fn execute(
        &self,
        p: &ExecutionPlan,
        _: usize,
        t: &Task,
        work: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        // Restart the entire sequence so all intermediate streams match.
        self.video.with_fallback(p, t, |encoder| {
            p.merge(&self.video, encoder, t, work, out.path())
        })
    }
}

use Column::{Codec as CodecColumn, Duration, Fps, Name, Number, OutputSize, Resolution};

pub const VIDEO_CONCAT: Tool = Tool(&Definition {
    id: "video-concat",
    title_key: "tools.video_concat.title",
    description_key: "tools.video_concat.description",
    action_key: "tools.video_concat.action",
    icon: "layers",
    model: ExecutionModel::Reduce,
    category: Category::Video,
    extension: "mp4",
    input_spec: registry::VIDEO_INPUT,
    parameter_spec: &[
        FORMAT,
        codec("h264"),
        Parameter::new("size", "params.canvas_edge", Kind::Size, "auto"),
        QUALITY,
        Parameter::new(
            "orientation",
            "params.orientation",
            Kind::Choice(&["auto", "portrait", "landscape"]),
            "auto",
        )
        .advanced(),
        Parameter::new("fps", "params.fps", Kind::Fps(false), "auto").advanced(),
        AUDIO,
        ENCODER,
        SPEED,
        CRF,
        QSCALE,
        BITRATE,
    ],
    table_spec: &[Number, Name, Resolution, Duration, Column::Status],
    optional: &[OutputSize, Fps, CodecColumn],
    compile: |s| {
        Ok(Arc::new(Concat {
            video: VideoOptions::new(s)?,
            size: s.size("size"),
            rate: s.rate(),
            horizontal: match s.value("orientation") {
                "portrait" => Some(false),
                "landscape" => Some(true),
                _ => None,
            },
        }))
    },
    result_summary: |_, _| String::new(),
});
