use super::*;
use dropmill_i18n::tr;
use video::*;

#[derive(Debug)]
struct Compress {
    video: VideoOptions,
    size: Size,
    rate: Rate,
}

impl Recipe for Compress {
    fn plan(&self, p: &mut ExecutionPlan, t: &Task) -> Result<()> {
        self.video.prepare(p, t)?;
        for item in &mut p.items {
            let Some(m) = &item.source.info else { continue };
            (item.width, item.height) = fit(
                m,
                match self.size {
                    Size::Pixels(n) => n,
                    Size::Original => u32::MAX,
                    Size::Auto => 720,
                },
                false,
            );
            item.fps = match self.rate {
                Rate::Fps(n) => Some(n),
                _ => m.fps,
            };
            self.video.configure(item, &p.encoder);
        }
        Ok(())
    }

    fn execute(
        &self,
        p: &ExecutionPlan,
        i: usize,
        t: &Task,
        _: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        self.video.with_fallback(p, t, |encoder| {
            p.transcode(&self.video, encoder, false, i, t, out.path())
        })?;
        t.phase(Some(i), Phase::Verifying);
        let m = p.media.probe(out.path(), t, Some(i))?;
        let item = &p.items[i];
        ensure!(
            (m.width, m.height) == (item.width, item.height)
                && m.audio == (self.video.audio && item.source.info.as_ref().unwrap().audio)
                && m.codec == self.video.codec.stream
                && (!m.audio || m.audio_codec.as_deref() == Some(self.video.format.audio)),
            "{}",
            tr("errors.unexpected_video_output")
        );
        Ok(())
    }
}

use Column::{Bytes, Duration, Fps, Name, OutputSize, Resolution};

pub const VIDEO_COMPRESS: Tool = Tool(&Definition {
    id: "video-compress",
    title_key: "tools.video_compress.title",
    description_key: "tools.video_compress.description",
    action_key: "tools.video_compress.action",
    icon: "minimize",
    model: ExecutionModel::Map,
    category: Category::Video,
    extension: "mp4",
    input_spec: registry::VIDEO_INPUT,
    parameter_spec: &[
        FORMAT,
        codec("h265"),
        Parameter::new("size", "params.shortest_edge", Kind::Size, "auto"),
        QUALITY,
        Parameter::new("fps", "params.fps", Kind::Fps(true), "original").advanced(),
        AUDIO,
        ENCODER,
        SPEED,
        CRF,
        QSCALE,
        BITRATE,
    ],
    table_spec: &[Name, Resolution, OutputSize, Bytes, Column::Status],
    optional: &[Duration, Fps, Column::Codec],
    compile: |s| {
        Ok(Arc::new(Compress {
            video: VideoOptions::new(s)?,
            size: s.size("size"),
            rate: s.rate(),
        }))
    },
    result_summary: |before, bytes| {
        format!(
            "{before} → {bytes} B ({:+.1}%)",
            (bytes as f64 / before.max(1) as f64 - 1.) * 100.
        )
    },
});
